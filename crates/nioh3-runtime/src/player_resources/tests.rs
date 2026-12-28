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

type GuardChange = (u64, Vec<u8>);

pub struct Memory {
    inner: InnerMemory,
    build: PlayerBuild,
    pub edits: RefCell<BTreeMap<u64, u8>>,
    pub ingot_owned: bool,
    pub fail_read_container: Option<LiveItemContainer>,
    pub reads: RefCell<Vec<(u64, usize)>>,
    pub read_fault: std::cell::Cell<Option<u64>>,
    pub guard_change: RefCell<Option<GuardChange>>,
    pub guard_read_fault: std::cell::Cell<Option<u64>>,
    pub bad_page: std::cell::Cell<Option<u64>>,
    pub pages: RefCell<Vec<(u64, usize)>>,
    image_checks: RefCell<Vec<(u64, usize)>>,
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
            reads: RefCell::new(Vec::new()),
            read_fault: std::cell::Cell::new(None),
            guard_change: RefCell::new(None),
            guard_read_fault: std::cell::Cell::new(None),
            bad_page: std::cell::Cell::new(None),
            pages: RefCell::new(Vec::new()),
            image_checks: RefCell::new(Vec::new()),
        };
        for &(rva, bytes) in offsets.all_sites() {
            m.put(BASE + rva, bytes);
        }
        for (i, v) in THRESHOLDS.iter().enumerate() {
            m.put(BASE + offsets.thresholds + i as u64 * 8, &v.to_le_bytes());
        }
        m.put(BASE + offsets.account, &ACCOUNT.to_le_bytes());
        m.put(BASE + offsets.clock_root, &0u64.to_le_bytes());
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

fn injected_error(detail: &str) -> RuntimeError {
    RuntimeError::InventoryChain {
        detail: detail.to_string(),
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
        self.reads.borrow_mut().push((at, n));
        if self.read_fault.get() == Some(at) {
            return Err(injected_error("injected unreadable target"));
        }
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
                    return Err(injected_error("injected container read failure"));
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

impl ResourceWriteView for Memory {
    fn check_account_image_data(&self, address: u64, size: usize) -> Result<(), RuntimeError> {
        self.image_checks.borrow_mut().push((address, size));
        if self.bad_page.get() == Some(address) {
            return Err(RuntimeError::RegionNotReadable { address, size });
        }
        Ok(())
    }

    fn check_private_data(&self, address: u64, size: usize) -> Result<(), RuntimeError> {
        self.pages.borrow_mut().push((address, size));
        if self.bad_page.get() == Some(address) {
            return Err(RuntimeError::RegionNotReadable { address, size });
        }
        if let Some((at, bytes)) = self.guard_change.borrow_mut().take() {
            self.put(at, &bytes);
        }
        if let Some(at) = self.guard_read_fault.take() {
            self.read_fault.set(Some(at));
        }
        Ok(())
    }
}

pub struct Writer<'a> {
    pub m: &'a Memory,
    pub writes: Vec<(u64, Vec<u8>)>,
    pub birth: u64,
    pub fail_at: Option<usize>,
    pub drop_write: bool,
    pub after_first: Option<GuardChange>,
    pub query_error: Option<u32>,
    pub protect_after_first: Option<u64>,
}

impl<'a> Writer<'a> {
    pub fn new(m: &'a Memory) -> Self {
        Self {
            m,
            writes: vec![],
            birth: 77,
            fail_at: None,
            drop_write: false,
            after_first: None,
            query_error: None,
            protect_after_first: None,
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
            return Err(injected_error("injected partial write"));
        }
        if !self.drop_write {
            self.m.put(a, d);
        }
        if self.writes.len() == 1 {
            if let Some((at, bytes)) = self.after_first.take() {
                self.m.put(at, &bytes);
            }
            self.m.bad_page.set(self.protect_after_first);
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
    fn exited_for_edit(&mut self) -> Result<bool, RuntimeError> {
        if let Some(code) = self.query_error {
            return Err(RuntimeError::ProcessQuery {
                pid: self.pid(),
                code,
                detail: "GetExitCodeProcess",
            });
        }
        Ok(false)
    }
    fn creation_filetime(&mut self) -> Result<Option<u64>, RuntimeError> {
        Ok(Some(self.birth))
    }
    fn close(&mut self) {}
}

#[cfg(test)]
const ALL_BUILDS: [PlayerBuild; 3] = [
    PlayerBuild::Pc202,
    PlayerBuild::Pc30002,
    PlayerBuild::Pc30101,
];

// R1: Normal healthy character across all 3 builds.
#[test]
fn r1_normal_healthy_character_modules_and_scoped_writes() {
    for build in ALL_BUILDS {
        let m = Memory::for_build(build);
        let partial = snapshot_at(&m, NOW, build).unwrap();
        let ids = [
            partial.ingot.as_available().unwrap().id(),
            partial.fragments.as_available().unwrap().id(),
            partial.glory.as_available().unwrap().id(),
            partial.clans.as_available().unwrap().id(),
        ];
        assert_eq!(
            ids.iter().collect::<std::collections::BTreeSet<_>>().len(),
            4
        );
        assert_ne!(partial.id(), ids[0]);
        assert_eq!(
            partial.clans.as_available().unwrap().current_clan_state,
            CurrentClanState::Synced
        );
        for (field, clan, value, widths) in [
            ("ingot", 0, INGOT_MAX, vec![8]),
            ("fragments", 0, 0, vec![4]),
            ("glory", 0, GLORY_MAX, vec![4, 4]),
            ("clan_rank", 3, 9, vec![8]),
            ("clan_rank", 7, 0, vec![8]),
        ] {
            let m = Memory::for_build(build);
            let module = ResourceModule::for_field(field).unwrap();
            let before = read_module_at(&m, NOW, build, module).unwrap();
            let original = m.edits.borrow().clone();
            let (next, patches) = before.plan(field, clan, value).unwrap();
            let mut w = Writer::new(&m);
            assert_eq!(
                apply_module_at(&m, &mut w, &before, field, clan, value, NOW),
                LiveEditOutcome::Verified,
                "{build:?} {field}"
            );
            assert_eq!(
                w.writes.iter().map(|(_, b)| b.len()).collect::<Vec<_>>(),
                widths
            );
            assert_eq!(read_module_at(&m, NOW, build, module).unwrap(), next);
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
}

// R2 & R3: Missing current_clan record (with other clans and with empty 0x21380).
#[test]
fn r2_r3_missing_current_clan_record_is_valid_and_does_not_call_clock() {
    for build in ALL_BUILDS {
        let offsets = PlayerOffsets::for_build(build);
        // R2: current_clan = 12 missing, clans [3, 7, 50] present.
        let m = Memory::for_build(build);
        m.put(ACCOUNT + 0x21220, &12u32.to_le_bytes());
        m.put(OWNER + offsets.clan, &12u32.to_le_bytes());
        // Even with a failing clock (Live with null clock_root), reading MUST succeed
        // because native 0x2B83073 returns early without calling clock()!
        let partial = snapshot_modules(&m, build, &ResourceModule::ALL).unwrap();
        assert!(partial.ingot.as_available().is_some());
        assert!(partial.fragments.as_available().is_some());
        assert!(partial.glory.as_available().is_some());
        let clans = partial.clans.as_available().unwrap();
        assert_eq!(clans.current_clan_id, 12);
        assert_eq!(clans.current_clan_state, CurrentClanState::RecordMissing);
        assert_eq!(clans.clock_reason, None);
        assert_eq!(clans.clans.len(), 3);
        let json = partial.json();
        assert_eq!(
            json["player_resources"]["modules"]["clans"]["current_clan_state"],
            "record_missing"
        );
        assert_eq!(json["player_resources"]["current_clan_id"], 12);

        // Editing ingot, fragments, glory, and existing clans 3/7/50 all verify via Live clock!
        for (field, clan, value) in [
            ("ingot", 0, 42),
            ("fragments", 0, 99),
            ("glory", 0, 500),
            ("clan_rank", 3, 9),
            ("clan_rank", 7, 8),
            ("clan_rank", 50, 7),
        ] {
            let module = ResourceModule::for_field(field).unwrap();
            let before = read_module(&m, build, module).unwrap();
            let mut w = Writer::new(&m);
            assert_eq!(
                apply_module(&m, &mut w, &before, field, clan, value),
                LiveEditOutcome::Verified,
                "{build:?} {field} clan={clan}"
            );
        }
        // Editing clan 12 (missing record) fails with PLAYER_RESOURCE_CLAN_RECORD_MISSING.
        let before_clans = read_module(&m, build, ResourceModule::Clans).unwrap();
        let err = before_clans.plan("clan_rank", 12, 5).unwrap_err();
        assert_eq!(err.code(), "PLAYER_RESOURCE_CLAN_RECORD_MISSING");

        // R3: current_clan = 12 with completely empty 0x21380 table.
        let m_empty = Memory::for_build(build);
        m_empty.put(ACCOUNT + 0x21220, &12u32.to_le_bytes());
        m_empty.put(OWNER + offsets.clan, &12u32.to_le_bytes());
        m_empty.put(ACCOUNT + 0x21380, &vec![0; 60 * 32]);
        let partial_empty = snapshot_modules(&m_empty, build, &ResourceModule::ALL).unwrap();
        let clans_empty = partial_empty.clans.as_available().unwrap();
        assert_eq!(clans_empty.current_clan_id, 12);
        assert_eq!(
            clans_empty.current_clan_state,
            CurrentClanState::RecordMissing
        );
        assert!(clans_empty.clans.is_empty());
        assert!(partial_empty.ingot.as_available().is_some());
        assert!(partial_empty.fragments.as_available().is_some());
        assert!(partial_empty.glory.as_available().is_some());
    }
}

// R4: Account/player clan mirror mismatch isolates strictly to clans.
#[test]
fn r4_account_player_clan_mirror_mismatch_isolates_to_clans() {
    for build in ALL_BUILDS {
        let offsets = PlayerOffsets::for_build(build);
        let m = Memory::for_build(build);
        m.put(ACCOUNT + 0x21220, &7u32.to_le_bytes());
        m.put(OWNER + offsets.clan, &3u32.to_le_bytes());

        let partial = snapshot_at(&m, NOW, build).unwrap();
        assert_eq!(
            partial.clans.unavailable_reason(),
            Some(PlayerResourceModuleReason::CurrentClanMirrorMismatch)
        );
        assert!(partial.ingot.as_available().is_some());
        assert!(partial.fragments.as_available().is_some());
        assert!(partial.glory.as_available().is_some());
        let json = partial.json();
        assert_eq!(
            json["player_resources"]["modules"]["clans"]["status"],
            "unavailable"
        );
        assert_eq!(
            json["player_resources"]["modules"]["clans"]["reason_code"],
            "current_clan_mirror_mismatch"
        );
        assert_eq!(json["player_resources"]["current_clan_id"], 0);
        assert_eq!(json["player_resources"]["clans"], json!([]));

        // Reading clans directly returns PLAYER_RESOURCE_CLAN_MIRROR_MISMATCH.
        let clan_err = read_module_at(&m, NOW, build, ResourceModule::Clans).unwrap_err();
        assert_eq!(clan_err.code(), "PLAYER_RESOURCE_CLAN_MIRROR_MISMATCH");

        // Ingot, fragments, and glory remain editable and Verified.
        for (field, value) in [("ingot", 42), ("fragments", 77), ("glory", 888)] {
            let module = ResourceModule::for_field(field).unwrap();
            let before = read_module_at(&m, NOW, build, module).unwrap();
            let mut w = Writer::new(&m);
            assert_eq!(
                apply_module_at(&m, &mut w, &before, field, 0, value, NOW),
                LiveEditOutcome::Verified,
                "{build:?} {field}"
            );
        }
    }
}

// R5: Clock failure degrades ONLY current_clan row; non-current clans & other modules remain editable.
#[test]
fn r5_clock_failure_isolates_to_current_clan_row_only() {
    for build in ALL_BUILDS {
        let m = Memory::for_build(build);
        // Test via live clock path (null clock_root in fixture) on Windows and via injected reason.
        let partial = snapshot_modules_with_clock_error(
            &m,
            ClockUnavailableReason::ClockPointerInvalid,
            build,
            &ResourceModule::ALL,
        )
        .unwrap();
        assert!(partial.ingot.as_available().is_some());
        assert!(partial.fragments.as_available().is_some());
        assert!(partial.glory.as_available().is_some());
        let clans = partial.clans.as_available().unwrap();
        assert_eq!(
            clans.current_clan_state,
            CurrentClanState::TenureClockUnavailable
        );
        assert_eq!(
            clans.clock_reason,
            Some(ClockUnavailableReason::ClockPointerInvalid)
        );
        let row7 = clans.clans.iter().find(|c| c.id == 7).unwrap();
        assert!(!row7.editable);
        assert_eq!(row7.tenure, None);
        assert_eq!(row7.rank(), None);
        assert_eq!(
            row7.read_only_reason,
            Some(ClanRowReadOnlyReason::TenureClockUnavailable)
        );
        // Non-current clans 3 and 50 stay editable.
        let row3 = clans.clans.iter().find(|c| c.id == 3).unwrap();
        assert!(row3.editable);
        assert_eq!(row3.tenure, Some(0));
        // Legacy flat clans array omits non-editable row 7.
        let json = partial.json();
        let legacy_ids: Vec<u64> = json["player_resources"]["clans"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["clan_id"].as_u64().unwrap())
            .collect();
        assert_eq!(legacy_ids, vec![3, 50]);

        // Writing current_clan 7 is rejected with PLAYER_RESOURCE_CLAN_CLOCK_UNAVAILABLE.
        let before_clans = ModuleSnapshot::Clans(clans.clone());
        assert_eq!(
            before_clans.plan("clan_rank", 7, 9).unwrap_err().code(),
            "PLAYER_RESOURCE_CLAN_CLOCK_UNAVAILABLE"
        );
        // Writing non-current clan 3 succeeds even with broken clock.
        let mut w = Writer::new(&m);
        assert_eq!(
            apply_module_with_clock_error(
                &m,
                &mut w,
                &before_clans,
                "clan_rank",
                3,
                9,
                ClockUnavailableReason::ClockPointerInvalid,
            ),
            LiveEditOutcome::Verified
        );

        // On Windows, also exercise real live clock_result with null clock_root.
        #[cfg(windows)]
        {
            let live_partial = snapshot_modules(&m, build, &ResourceModule::ALL).unwrap();
            let live_clans = live_partial.clans.as_available().unwrap();
            assert_eq!(
                live_clans.current_clan_state,
                CurrentClanState::TenureClockUnavailable
            );
            assert_eq!(
                live_clans.clock_reason,
                Some(ClockUnavailableReason::ClockPointerInvalid)
            );
        }
    }
}

// R6: Non-10MHz QPC clock arithmetic parity with 0x346238 + 0x1B62CBA.
#[test]
fn r6_non_10mhz_qpc_clock_parity() {
    // 10 MHz fast path: counter = 250_000_000 (25 s), anchor = 5_000_000_000 (5 s), base = 1000 -> 1020
    assert_eq!(
        compute_clock_seconds(250_000_000, 10_000_000, 5_000_000_000, 1000),
        Ok(1020)
    );
    // 3.579545 MHz (ACPI PM timer): 100 seconds -> qpc_ns = 100_000_000_000
    assert_eq!(
        compute_clock_seconds(357_954_500, 3_579_545, 0, 500),
        Ok(600)
    );
    // 24 MHz (modern Intel/AMD invariant TSC): 123.5 seconds -> qpc_ns = 123_500_000_000
    assert_eq!(
        compute_clock_seconds(24_000_000 * 123 + 12_000_000, 24_000_000, 500_000_000, 100),
        Ok(223)
    );
    // Large counter (> 30 days uptime at 24 MHz) without i64 overflow in q*1e9 + r*1e9/freq
    let freq = 24_000_000i64;
    let secs = 3_000_000i64;
    let anchor = 1_000_000i64 * 1_000_000_000;
    assert_eq!(
        compute_clock_seconds(secs * freq, freq, anchor, 1_700_000_000),
        Ok(1_702_000_000)
    );
    assert_eq!(
        compute_clock_seconds(100, 0, 0, 0),
        Err(ClockUnavailableReason::ClockFrequencyInvalid)
    );
    assert_eq!(
        compute_clock_seconds(-1, 10_000_000, 0, 0),
        Err(ClockUnavailableReason::ClockArithmeticOutOfBounds)
    );
}

// R7: account pointer invalid isolates to glory & clans; ingot & fragments stay editable.
#[test]
fn r7_account_pointer_invalid_preserves_ingot_and_fragments() {
    for build in ALL_BUILDS {
        let offsets = PlayerOffsets::for_build(build);
        let m = Memory::for_build(build);
        m.put(BASE + offsets.account, &0u64.to_le_bytes());

        let partial = snapshot_modules(&m, build, &ResourceModule::ALL).unwrap();
        assert!(partial.ingot.as_available().is_some());
        assert!(partial.fragments.as_available().is_some());
        assert_eq!(
            partial.glory.unavailable_reason(),
            Some(PlayerResourceModuleReason::AccountPointerInvalid)
        );
        assert_eq!(
            partial.clans.unavailable_reason(),
            Some(PlayerResourceModuleReason::AccountPointerInvalid)
        );
        for (field, value) in [("ingot", 999), ("fragments", 555)] {
            let module = ResourceModule::for_field(field).unwrap();
            let before = read_module(&m, build, module).unwrap();
            let mut w = Writer::new(&m);
            assert_eq!(
                apply_module(&m, &mut w, &before, field, 0, value),
                LiveEditOutcome::Verified
            );
        }
    }
}

// R8: Ingot absent and all 6 container unavailable states preserve other modules.
#[test]
fn r8_ingot_ownership_states_and_container_failures_do_not_block_other_resources() {
    for build in ALL_BUILDS {
        let mut owned = Memory::for_build(build);
        let snap_owned = snapshot_at(&owned, NOW, build).unwrap();
        let ing_owned = snap_owned.ingot.as_available().unwrap();
        assert_eq!(ing_owned.ingot_ownership_state, IngotOwnershipState::Owned);
        assert_eq!(ing_owned.ingot_ownership_reason, None);

        owned.ingot_owned = false;
        let snap_absent = snapshot_at(&owned, NOW, build).unwrap();
        let ing_absent = snap_absent.ingot.as_available().unwrap();
        assert_eq!(
            ing_absent.ingot_ownership_state,
            IngotOwnershipState::Absent
        );
        assert_eq!(
            ModuleSnapshot::Ingot(ing_absent.clone())
                .plan("ingot", 0, 42)
                .unwrap_err()
                .code(),
            "PLAYER_RESOURCE_INGOT_ABSENT"
        );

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
            let partial = snapshot_at(&m, NOW, build).unwrap();
            let ingot = partial.ingot.as_available().unwrap();
            assert_eq!(
                ingot.ingot_ownership_state,
                IngotOwnershipState::Unavailable
            );
            assert_eq!(ingot.ingot_ownership_reason, Some(expected_reason));
            assert_eq!(
                ModuleSnapshot::Ingot(ingot.clone())
                    .plan("ingot", 0, 42)
                    .unwrap_err()
                    .code(),
                "PLAYER_RESOURCE_INGOT_UNAVAILABLE"
            );
            let mut w = Writer::new(&m);
            assert_eq!(
                apply_module_at(
                    &m,
                    &mut w,
                    &partial.module_snapshot(ResourceModule::Fragments).unwrap(),
                    "fragments",
                    0,
                    54321,
                    NOW,
                ),
                LiveEditOutcome::Verified
            );
            assert_eq!(
                apply_module_at(
                    &m,
                    &mut w,
                    &partial.module_snapshot(ResourceModule::Glory).unwrap(),
                    "glory",
                    0,
                    500,
                    NOW,
                ),
                LiveEditOutcome::Verified
            );
            assert_eq!(
                apply_module_at(
                    &m,
                    &mut w,
                    &partial.module_snapshot(ResourceModule::Clans).unwrap(),
                    "clan_rank",
                    3,
                    9,
                    NOW,
                ),
                LiveEditOutcome::Verified
            );
        }
    }
}

// R9: Glory desync (sequence & mirror) isolates to glory across all 3 builds.
#[test]
fn r9_glory_desync_isolates_strictly_to_glory() {
    for build in ALL_BUILDS {
        let offsets = PlayerOffsets::for_build(build);
        // Sequence mismatch: all builds keep glory Available with editable=false + sequence_mismatch.
        let m = Memory::for_build(build);
        m.put(OWNER + offsets.sequence, &100u64.to_le_bytes());
        let partial = snapshot_at(&m, NOW, build).unwrap();
        let glory = partial.glory.as_available().unwrap();
        assert!(!glory.editable());
        assert_eq!(
            glory.edit_block_reason,
            Some(GloryEditBlockReason::SequenceMismatch)
        );
        assert_eq!(
            ModuleSnapshot::Glory(glory.clone())
                .plan("glory", 0, 99)
                .unwrap_err()
                .code(),
            "PLAYER_RESOURCE_GLORY_DESYNC"
        );
        // Other 3 modules remain editable.
        let mut w = Writer::new(&m);
        assert_eq!(
            apply_module_at(
                &m,
                &mut w,
                &partial.module_snapshot(ResourceModule::Fragments).unwrap(),
                "fragments",
                0,
                99,
                NOW,
            ),
            LiveEditOutcome::Verified
        );

        // Mirror mismatch: Pc202 yields Unavailable(GloryMirrorMismatch); Pc30002/Pc30101 yield Available editable=false + mirror_mismatch.
        let m2 = Memory::for_build(build);
        m2.put(OWNER + offsets.glory, &999u32.to_le_bytes());
        let partial2 = snapshot_at(&m2, NOW, build).unwrap();
        if build == PlayerBuild::Pc202 {
            assert_eq!(
                partial2.glory.unavailable_reason(),
                Some(PlayerResourceModuleReason::GloryMirrorMismatch)
            );
            assert_eq!(
                read_module_at(&m2, NOW, build, ResourceModule::Glory)
                    .unwrap_err()
                    .code(),
                "PLAYER_RESOURCE_GLORY_DESYNC"
            );
        } else {
            let g2 = partial2.glory.as_available().unwrap();
            assert!(!g2.editable());
            assert_eq!(
                g2.edit_block_reason,
                Some(GloryEditBlockReason::MirrorMismatch)
            );
        }
        assert!(partial2.ingot.as_available().is_some());
        assert!(partial2.fragments.as_available().is_some());
        assert!(partial2.clans.as_available().is_some());
    }
}

// R10: Per-module signature / threshold / range corruption isolates to ONLY that module.
#[test]
fn r10_per_module_corruption_isolates_to_target_module() {
    for build in ALL_BUILDS {
        let offsets = PlayerOffsets::for_build(build);
        // 1. Corrupt ingot_sites
        let m = Memory::for_build(build);
        let addr = BASE + offsets.ingot_sites[0].0;
        let orig = m.read(addr, 1).unwrap()[0];
        m.put(addr, &[orig ^ 1]);
        let p = snapshot_at(&m, NOW, build).unwrap();
        assert_eq!(
            p.ingot.unavailable_reason(),
            Some(PlayerResourceModuleReason::SignatureMismatch)
        );
        assert!(p.fragments.as_available().is_some());
        assert!(p.glory.as_available().is_some());
        assert!(p.clans.as_available().is_some());

        // 2. Corrupt fragments_sites
        let m = Memory::for_build(build);
        let addr = BASE + offsets.fragments_sites[0].0;
        let orig = m.read(addr, 1).unwrap()[0];
        m.put(addr, &[orig ^ 1]);
        let p = snapshot_at(&m, NOW, build).unwrap();
        assert_eq!(
            p.fragments.unavailable_reason(),
            Some(PlayerResourceModuleReason::SignatureMismatch)
        );
        assert!(p.ingot.as_available().is_some());
        assert!(p.glory.as_available().is_some());
        assert!(p.clans.as_available().is_some());

        // 3. Corrupt glory_sites (trailing byte)
        let m = Memory::for_build(build);
        let site = offsets.glory_sites[offsets.glory_sites.len() - 1];
        let addr = BASE + site.0 + site.1.len() as u64 - 1;
        let orig = m.read(addr, 1).unwrap()[0];
        m.put(addr, &[orig ^ 1]);
        let p = snapshot_at(&m, NOW, build).unwrap();
        assert_eq!(
            p.glory.unavailable_reason(),
            Some(PlayerResourceModuleReason::SignatureMismatch)
        );
        assert!(p.ingot.as_available().is_some());
        assert!(p.fragments.as_available().is_some());
        assert!(p.clans.as_available().is_some());

        // 4. Corrupt clans_sites
        let m = Memory::for_build(build);
        let site = offsets.clans_sites[offsets.clans_sites.len() - 1];
        let addr = BASE + site.0 + site.1.len() as u64 - 1;
        let orig = m.read(addr, 1).unwrap()[0];
        m.put(addr, &[orig ^ 1]);
        let p = snapshot_at(&m, NOW, build).unwrap();
        assert_eq!(
            p.clans.unavailable_reason(),
            Some(PlayerResourceModuleReason::SignatureMismatch)
        );
        assert!(p.ingot.as_available().is_some());
        assert!(p.fragments.as_available().is_some());
        assert!(p.glory.as_available().is_some());

        // 5. Corrupt THRESHOLDS -> only clans fails
        let m = Memory::for_build(build);
        m.put(BASE + offsets.thresholds, &1u64.to_le_bytes());
        let p = snapshot_at(&m, NOW, build).unwrap();
        assert_eq!(
            p.clans.unavailable_reason(),
            Some(PlayerResourceModuleReason::ThresholdsMismatch)
        );
        assert!(p.ingot.as_available().is_some());
        assert!(p.fragments.as_available().is_some());
        assert!(p.glory.as_available().is_some());

        // 6. Corrupt fragments range -> only fragments fails
        let m = Memory::for_build(build);
        m.put(OWNER + 0x20, &u32::MAX.to_le_bytes());
        let p = snapshot_at(&m, NOW, build).unwrap();
        assert_eq!(
            p.fragments.unavailable_reason(),
            Some(PlayerResourceModuleReason::ValueOutOfRange)
        );
        assert!(p.ingot.as_available().is_some());
        assert!(p.glory.as_available().is_some());
        assert!(p.clans.as_available().is_some());

        // 7. Duplicate clan ID -> only clans fails
        let m = Memory::for_build(build);
        m.put(ACCOUNT + 0x21380 + 32, &3u32.to_le_bytes());
        let p = snapshot_at(&m, NOW, build).unwrap();
        assert_eq!(
            p.clans.unavailable_reason(),
            Some(PlayerResourceModuleReason::CorruptedClanTable)
        );
        assert!(p.ingot.as_available().is_some());
        assert!(p.fragments.as_available().is_some());
        assert!(p.glory.as_available().is_some());
    }
}

// R11: Write-time isolation proves ingot & fragments never read account, clock, or clan table.
#[test]
fn r11_write_time_isolation_ingot_and_fragments_never_touch_account_or_clock() {
    for build in ALL_BUILDS {
        let offsets = PlayerOffsets::for_build(build);
        let m = Memory::for_build(build);
        // Break account pointer, clan mirror, clock, and glory sequence simultaneously!
        m.put(BASE + offsets.account, &0u64.to_le_bytes());
        m.put(BASE + offsets.clock_root, &0u64.to_le_bytes());
        m.put(OWNER + offsets.clan, &99u32.to_le_bytes());
        m.put(OWNER + offsets.sequence, &999u64.to_le_bytes());

        for (field, value) in [("fragments", 4242), ("ingot", 88888)] {
            let module = ResourceModule::for_field(field).unwrap();
            m.reads.borrow_mut().clear();
            let before = read_module(&m, build, module).unwrap();
            let mut w = Writer::new(&m);
            assert_eq!(
                apply_module(&m, &mut w, &before, field, 0, value),
                LiveEditOutcome::Verified,
                "{build:?} {field}"
            );
            // Assert zero reads touched account_rva, clock_root, ACCOUNT range, or thresholds.
            let reads = m.reads.borrow();
            assert!(
                !reads.iter().any(|&(at, _)| at == BASE + offsets.account
                    || at == BASE + offsets.clock_root
                    || at == BASE + offsets.thresholds
                    || (ACCOUNT..ACCOUNT + 0x30000).contains(&at)),
                "{build:?} {field} unexpectedly touched account/clock/clans"
            );
        }
    }
}

#[test]
fn bounds_noops_tenure_steps_and_partial_glory_write_checks() {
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
    let partial = snapshot_at(&m, NOW, PlayerBuild::Pc202).unwrap();
    let ingot = partial.module_snapshot(ResourceModule::Ingot).unwrap();
    let frags = partial.module_snapshot(ResourceModule::Fragments).unwrap();
    let glory = partial.module_snapshot(ResourceModule::Glory).unwrap();
    let clans = partial.module_snapshot(ResourceModule::Clans).unwrap();

    assert_eq!(
        ingot.plan("ingot", 0, INGOT_MAX + 1).unwrap_err().code(),
        "PLAYER_RESOURCE_VALUE_OUT_OF_RANGE"
    );
    assert_eq!(
        frags
            .plan("fragments", 0, FRAGMENTS_MAX + 1)
            .unwrap_err()
            .code(),
        "PLAYER_RESOURCE_VALUE_OUT_OF_RANGE"
    );
    assert_eq!(
        glory.plan("glory", 0, GLORY_MAX + 1).unwrap_err().code(),
        "PLAYER_RESOURCE_VALUE_OUT_OF_RANGE"
    );
    assert_eq!(
        glory.plan("glory", 0, 12345).unwrap_err().code(),
        "PLAYER_RESOURCE_NO_CHANGE"
    );
    assert_eq!(
        glory.plan("glory", 3, 1).unwrap_err().code(),
        "PLAYER_RESOURCE_VALUE_OUT_OF_RANGE"
    );
    assert_eq!(
        clans.plan("clan_rank", 3, 10).unwrap_err().code(),
        "PLAYER_RESOURCE_VALUE_OUT_OF_RANGE"
    );
    assert_eq!(
        clans.plan("clan_rank", 49, 9).unwrap_err().code(),
        "PLAYER_RESOURCE_CLAN_RECORD_MISSING"
    );

    // Tenure blocks lower rank.
    let mut clans_with_tenure = partial.clans.as_available().unwrap().clone();
    clans_with_tenure.clans[0].tenure = Some(3200);
    assert_eq!(
        ModuleSnapshot::Clans(clans_with_tenure.clone())
            .plan("clan_rank", 3, 1)
            .unwrap_err()
            .code(),
        "PLAYER_RESOURCE_CLAN_TENURE_BLOCKS_RANK"
    );
    let (next_clans, _) = ModuleSnapshot::Clans(clans_with_tenure)
        .plan("clan_rank", 3, 9)
        .unwrap();
    if let ModuleSnapshot::Clans(c) = next_clans {
        assert_eq!(c.clans[0].stored, 56800);
    } else {
        panic!("expected clans snapshot");
    }

    // PID birth reuse rejects without writing (and preserves PLAYER_RESOURCE_* code); partial Glory write is Uncertain.
    let mut w = Writer::new(&m);
    w.birth = 78;
    match apply_module_at(&m, &mut w, &glory, "glory", 0, 99, NOW) {
        LiveEditOutcome::Rejected(msg) => {
            assert!(
                msg.contains("PLAYER_RESOURCE_SNAPSHOT_STALE"),
                "expected PLAYER_RESOURCE_SNAPSHOT_STALE prefix, got: {msg}"
            );
        }
        other @ (LiveEditOutcome::Verified | LiveEditOutcome::Uncertain(_)) => {
            panic!("expected Rejected, got {other:?}")
        }
    }
    assert!(w.writes.is_empty());
    w.birth = 77;
    w.fail_at = Some(2);
    assert!(matches!(
        apply_module_at(&m, &mut w, &glory, "glory", 0, 99, NOW),
        LiveEditOutcome::Uncertain(_)
    ));
    assert_eq!(w.writes.len(), 2);
}

#[test]
fn partial_request_only_populates_requested_modules_and_marks_others_not_requested() {
    let m = Memory::for_build(PlayerBuild::Pc30101);
    let partial =
        snapshot_modules_at(&m, NOW, PlayerBuild::Pc30101, &[ResourceModule::Ingot]).unwrap();
    let json = partial.json();
    assert_eq!(
        json["player_resources"]["modules"]["ingot"]["status"],
        "available"
    );
    assert_eq!(
        json["player_resources"]["modules"]["fragments"]["status"],
        "not_requested"
    );
    assert_eq!(
        json["player_resources"]["modules"]["glory"]["status"],
        "not_requested"
    );
    assert_eq!(
        json["player_resources"]["modules"]["clans"]["status"],
        "not_requested"
    );
    // Single-module request: top-level snapshot_id equals that module's snapshot_id.
    assert_eq!(
        json["player_resources"]["snapshot_id"],
        json["player_resources"]["modules"]["ingot"]["snapshot_id"]
    );
    // Fail-closed placeholders for non-requested modules.
    assert_eq!(json["player_resources"]["fragments"], "0");
    assert_eq!(json["player_resources"]["glory"], "0");
    assert_eq!(json["player_resources"]["glory_editable"], false);
    assert_eq!(json["player_resources"]["current_clan_id"], 0);
    assert_eq!(json["player_resources"]["clans"], json!([]));
}

#[test]
fn cold_clock_signed_domain_rollbacks_and_fractional_ticks() {
    let overflow = Err(ClockUnavailableReason::ClockArithmeticOutOfBounds);
    // The low signed multiply would produce 999 instead of the wide 1000.
    assert_eq!(
        compute_clock_seconds(9_500_000_000, 10_000_000_000, 500_000_000, 1_000),
        overflow
    );
    assert_eq!(compute_clock_seconds(5, 3, 666_666_666, 10), Ok(11));
    assert_eq!(compute_clock_seconds(5, 3, 666_666_667, 10), Ok(10));
    assert_eq!(compute_clock_seconds(0, 3, 999_999_999, 2), Ok(2));
    assert_eq!(compute_clock_seconds(0, 3, 1_000_000_000, 2), Ok(1));
    assert_eq!(compute_clock_seconds(0, 3, 1_000_000_000, 0), overflow);
    assert_eq!(compute_clock_seconds(0, 3, i64::MIN, 1), overflow);
    assert_eq!(
        compute_clock_seconds(0, 3, -i64::MAX, u32::MAX),
        Ok(13_518_339_331)
    );
    assert_eq!(
        compute_clock_seconds(i64::MAX / 100 + 1, 10_000_000, 100, 0),
        overflow
    );
    assert_eq!(
        compute_clock_seconds(100, -1, 0, 0),
        Err(ClockUnavailableReason::ClockFrequencyInvalid)
    );
}

#[cfg(test)]
struct Transition<'a> {
    memory: &'a Memory,
    trigger: u64,
    changes: RefCell<Vec<GuardChange>>,
}

#[cfg(test)]
impl InventoryMemory for Transition<'_> {
    fn module_base(&self) -> u64 {
        BASE
    }
    fn process(&self) -> InventoryProcess {
        self.memory.process()
    }
    fn recheck_creation_filetime(&self) -> Result<u64, RuntimeError> {
        Ok(77)
    }
    fn read(&self, at: u64, size: usize) -> Result<Vec<u8>, RuntimeError> {
        let bytes = self.memory.read(at, size)?;
        if at == self.trigger {
            for (address, replacement) in self.changes.take() {
                self.memory.put(address, &replacement);
            }
        }
        Ok(bytes)
    }
}

#[test]
fn same_process_readable_old_inventory_manager_and_player_do_not_authorize_an_ingot_edit() {
    let build = PlayerBuild::Pc30101;
    let layout = build.character_layout();
    let manager = BASE + layout.inventory_pointer_rva;
    let player = BASE + layout.player_pointer_rva;
    let old_manager = 0x300000000;
    let new_data = 0x320000000u64;
    let new_player = 0x220000000u64;
    let new_manager = 0x330000000u64;
    for (address, replacement) in [
        (old_manager, new_data),
        (manager, new_manager),
        (player, new_player),
    ] {
        let memory = Memory::for_build(build);
        let reviewed = read_module_at(&memory, NOW, build, ResourceModule::Ingot).unwrap();
        memory.put(
            new_manager,
            &crate::prestige::test_fixture::m_data(build).to_le_bytes(),
        );
        memory.put(
            new_player,
            &(BASE + layout.player_vtable_rva.unwrap()).to_le_bytes(),
        );
        for kind in [
            crate::pc30001::Container::Equipment,
            crate::pc30001::Container::ScrollMain,
        ] {
            let (offset, stride, count) = kind.layout();
            memory.put(
                new_data + offset + (stride * count) as u64,
                &(count as u64).to_le_bytes(),
            );
        }
        let old = memory.read(address, 8).unwrap();
        let transition = Transition {
            memory: &memory,
            trigger: OWNER + 0x30,
            changes: RefCell::new(vec![(address, replacement.to_le_bytes().to_vec())]),
        };
        assert!(read_ingot(&transition, build).is_err());
        if address == manager {
            let current = read_ingot(&memory, build).unwrap();
            assert!(current.ingot_owned);
            assert_ne!(current.id(), reviewed.id());
        }
        memory.put(address, &old);
        assert_eq!(read_ingot(&memory, build).unwrap().id(), reviewed.id());
        *memory.guard_change.borrow_mut() = Some((address, replacement.to_le_bytes().to_vec()));
        let mut writer = Writer::new(&memory);
        assert!(matches!(
            apply_module_at(&memory, &mut writer, &reviewed, "ingot", 0, 10, NOW),
            LiveEditOutcome::Rejected(_)
        ));
        assert!(writer.writes.is_empty());
    }
}

#[test]
fn legacy_requires_two_whole_passes_and_shared_bindings() {
    let build = PlayerBuild::Pc202;
    let m = Memory::fixture();
    let ingot = read_module_at(&m, NOW, build, ResourceModule::Ingot).unwrap();
    // v0.8.26 did not include inventory identity in the module digest.
    assert_eq!(
        ingot.previous_receipt_id(),
        "96fff9820900d39420dbe75e8232df121d643eadcc266b90fca8b37b8c2cffdb"
    );
    assert_ne!(ingot.previous_receipt_id(), ingot.receipt_id(0));
    // Independently hashed in a9380721 Snapshot/Clan field order with the
    // fixture's decimal addresses, join value and three rank rows.
    assert_eq!(
        legacy_snapshot_id_at(&m, NOW, build).unwrap().unwrap().2,
        "e0ff00cab0e4bd872f4233fc66264f6345bf4785d2128d7d585bf871678fb465"
    );
    m.put(OWNER + 0x20, &99u32.to_le_bytes());
    let torn = Transition {
        memory: &m,
        trigger: OWNER + 0x30,
        changes: RefCell::new(vec![
            (OWNER + 0x30, 13u64.to_le_bytes().to_vec()),
            (OWNER + 0x20, 12345u32.to_le_bytes().to_vec()),
        ]),
    };
    assert_eq!(legacy_snapshot_id_at(&torn, NOW, build).unwrap(), None);
    let wrapper = 0x300002000u64;
    m.put(wrapper, &OWNER.to_le_bytes());
    let moved = Transition {
        memory: &m,
        trigger: OWNER + 0x30,
        changes: RefCell::new(vec![(
            BASE + build.wrapper_rva(),
            wrapper.to_le_bytes().to_vec(),
        )]),
    };
    assert_eq!(legacy_snapshot_id_at(&moved, NOW, build).unwrap(), None);
}

#[test]
fn guard_rejects_before_attempt_one_and_retains_uncertainty_after_it() {
    for build in ALL_BUILDS {
        let offsets = PlayerOffsets::for_build(build);
        for (at, data) in [
            (ACCOUNT + 0x21268, 89u64.to_le_bytes().to_vec()),
            (OWNER + offsets.sequence, 89u64.to_le_bytes().to_vec()),
            (BASE + offsets.account, (ACCOUNT + 8).to_le_bytes().to_vec()),
            (BASE + build.wrapper_rva(), 0u64.to_le_bytes().to_vec()),
            (ACCOUNT + 0x21274, 17u32.to_le_bytes().to_vec()),
            (OWNER + offsets.glory, 17u32.to_le_bytes().to_vec()),
        ] {
            let m = Memory::for_build(build);
            let before = read_module_at(&m, NOW, build, ResourceModule::Glory).unwrap();
            let mut w = Writer::new(&m);
            w.after_first = Some((at, data.clone()));
            assert!(matches!(
                apply_module_at(&m, &mut w, &before, "glory", 0, 42, NOW),
                LiveEditOutcome::Uncertain(_)
            ));
            assert_eq!(
                w.writes,
                vec![(ACCOUNT + 0x21274, 42u32.to_le_bytes().to_vec())]
            );
            let m = Memory::for_build(build);
            let mut w = Writer::new(&m);
            *m.guard_change.borrow_mut() = Some((at, data));
            assert!(matches!(
                apply_module_at(&m, &mut w, &before, "glory", 0, 42, NOW),
                LiveEditOutcome::Rejected(_)
            ));
            assert!(w.writes.is_empty());
        }
        let m = Memory::for_build(build);
        let mut w = Writer::new(&m);
        let before = read_module_at(&m, NOW, build, ResourceModule::Glory).unwrap();
        m.bad_page.set(Some(OWNER + offsets.glory));
        assert!(matches!(
            apply_module_at(&m, &mut w, &before, "glory", 0, 42, NOW),
            LiveEditOutcome::Rejected(_)
        ));
        assert!(w.writes.is_empty());
        m.bad_page.set(None);
        w.protect_after_first = Some(OWNER + offsets.glory);
        assert!(matches!(
            apply_module_at(&m, &mut w, &before, "glory", 0, 42, NOW),
            LiveEditOutcome::Uncertain(_)
        ));
        assert_eq!(w.writes.len(), 1);

        let m = Memory::for_build(build);
        let mut w = Writer::new(&m);
        let before = read_module_at(&m, NOW, build, ResourceModule::Clans).unwrap();
        *m.guard_change.borrow_mut() = Some((ACCOUNT + 0x21380, 4u32.to_le_bytes().to_vec()));
        assert!(matches!(
            apply_module_at(&m, &mut w, &before, "clan_rank", 3, 9, NOW),
            LiveEditOutcome::Rejected(_)
        ));
        assert!(w.writes.is_empty());
    }
}

#[test]
fn non_current_table_ignores_clock_code_join_and_pointer_even_when_current_is_present() {
    for build in ALL_BUILDS {
        let m = Memory::for_build(build);
        let offsets = PlayerOffsets::for_build(build);
        let review = read_module_at(&m, NOW, build, ResourceModule::Clans).unwrap();
        let clock_site = BASE + offsets.clock_sites[0].0;
        let corrupt = m.read(clock_site, 1).unwrap()[0] ^ 1;
        let transition = Transition {
            memory: &m,
            trigger: clock_site,
            changes: RefCell::new(vec![(clock_site, vec![corrupt])]),
        };
        let during =
            snapshot_modules_at(&transition, NOW, build, &[ResourceModule::Clans]).unwrap();
        let table = during.clans.as_available().unwrap();
        assert_eq!(
            table.clock_reason,
            Some(ClockUnavailableReason::ClockChangedWhileReading)
        );
        assert!(table.plan(3, 9).is_ok());
        assert!(table.plan(7, 9).is_err());
        m.read_fault.set(Some(ACCOUNT + 0x21280));
        let blocked = read_clans(&m, build).unwrap();
        assert_eq!(
            blocked.current_clan_state,
            CurrentClanState::TenureClockUnavailable
        );
        assert!(blocked.plan(3, 9).is_ok());
        assert!(blocked.plan(7, 9).is_err());
        assert!(!review.matches_review(7, &blocked.id()));
        m.reads.borrow_mut().clear();
        let mut writer = Writer::new(&m);
        let focused = read_for_edit(&m, build, ResourceModule::Clans, 3).unwrap();
        assert!(focused.matches_review(3, &review.id()));
        assert!(focused.matches_review(3, &blocked.id()));
        assert!(focused.matches_review(3, &table.id()));
        let mut altered = review.id();
        let digit = if altered.ends_with('0') { "1" } else { "0" };
        altered.replace_range(63.., digit);
        assert!(!focused.matches_review(3, &altered));
        assert_eq!(
            apply_module(&m, &mut writer, &review, "clan_rank", 3, 9),
            LiveEditOutcome::Verified
        );
        assert_eq!(
            writer.writes,
            vec![(ACCOUNT + 0x21390, 60_000u64.to_le_bytes().to_vec())]
        );
        assert!(m
            .reads
            .borrow()
            .iter()
            .all(|&(at, _)| at != BASE + offsets.clock_root
                && at != ACCOUNT + 0x21280
                && offsets.clock_sites.iter().all(|(rva, _)| at != BASE + rva)));
    }
}

#[test]
fn unknown_writer_exit_status_never_admits_a_write() {
    let m = Memory::fixture();
    let target = read_module_at(&m, NOW, PlayerBuild::Pc202, ResourceModule::Fragments).unwrap();
    let mut writer = Writer::new(&m);
    for (code, expected) in [
        (5, "PLAYER_RESOURCE_OPEN_DENIED"),
        (50, "PLAYER_RESOURCE_REFUSED"),
    ] {
        writer.query_error = Some(code);
        assert_eq!(writer.exited(), Ok(false));
        assert!(
            matches!(apply_module(&m, &mut writer, &target, "fragments", 0, 42), LiveEditOutcome::Rejected(reason) if reason.starts_with(expected))
        );
        assert!(writer.writes.is_empty());
    }
}

#[test]
fn image_account_pairs_with_private_mirror_and_rechecks_before_commit() {
    let build = PlayerBuild::Pc30101;
    let offsets = PlayerOffsets::for_build(build);
    let image = BASE + 0x4ef1a50;
    let glory = image + 0x21274;
    let mirror = OWNER + offsets.glory;
    let fixture = || {
        let m = Memory::for_build(build);
        // Move only the synthetic account. Do not depend on production offsets for these rows.
        let data = m.read(ACCOUNT + 0x21380, 60 * 32).unwrap();
        m.put(image + 0x21380, &data);
        for (field, width) in [(0x21220, 4), (0x21268, 8), (0x21274, 4), (0x21280, 8)] {
            m.put(image + field, &m.read(ACCOUNT + field, width).unwrap());
        }
        m.put(BASE + offsets.account, &image.to_le_bytes());
        m
    };
    for bad in [None, Some(glory), Some(mirror)] {
        let m = fixture();
        m.bad_page.set(bad);
        let before = read_module_at(&m, NOW, build, ResourceModule::Glory).unwrap();
        let mut writer = Writer::new(&m);
        let outcome = apply_module_at(&m, &mut writer, &before, "glory", 0, 42, NOW);
        if bad.is_some() {
            assert!(matches!(outcome, LiveEditOutcome::Rejected(_)));
            assert!(writer.writes.is_empty());
        } else {
            assert_eq!(outcome, LiveEditOutcome::Verified);
            assert_eq!(writer.writes.len(), 2);
            // Each field is checked as the counterpart once and as the destination twice.
            assert_eq!(*m.image_checks.borrow(), [(glory, 4); 3]);
            assert_eq!(*m.pages.borrow(), [(mirror, 4); 3]);
        }
    }
    let m = fixture();
    let before = read_module_at(&m, NOW, build, ResourceModule::Glory).unwrap();
    let mut writer = Writer::new(&m);
    writer.protect_after_first = Some(glory);
    assert!(matches!(
        apply_module_at(&m, &mut writer, &before, "glory", 0, 42, NOW),
        LiveEditOutcome::Uncertain(_)
    ));
    assert_eq!(writer.writes.len(), 1);

    let m = fixture();
    let before = read_module_at(&m, NOW, build, ResourceModule::Clans).unwrap();
    let mut writer = Writer::new(&m);
    assert_eq!(
        apply_module_at(&m, &mut writer, &before, "clan_rank", 3, 9, NOW),
        LiveEditOutcome::Verified
    );
    assert_eq!(*m.image_checks.borrow(), [(image + 0x21390, 8); 2]);
    assert!(m.pages.borrow().is_empty());
}

#[test]
fn account_image_policy_is_build_field_and_width_bound() {
    let account = BASE + 0x4ef1a50;
    let build = PlayerBuild::Pc30101;
    let glory = ResourceModule::Glory;
    let clans = ResourceModule::Clans;
    let allowed = |module, offset, size| {
        account_image_slot(build, module, BASE, account, account + offset, size)
    };
    assert!(allowed(glory, 0x21274, 4));
    assert!(!allowed(glory, 0x21274, 8));
    assert!(!allowed(glory, 0x634c, 4));
    assert!(!allowed(clans, 0x21274, 4));
    for i in 0..60 {
        let offset = 0x21390 + i * 32;
        assert!(allowed(clans, offset, 8));
        assert!(!allowed(clans, offset, 4));
        assert!(!allowed(clans, offset + 1, 8));
        assert!(!allowed(glory, offset, 8));
    }
    assert!(!allowed(clans, 0x21390 + 60 * 32, 8));
    assert!(!account_image_slot(
        PlayerBuild::Pc30002,
        glory,
        BASE,
        account,
        account + 0x21274,
        4
    ));
    assert!(!account_image_slot(
        build,
        glory,
        BASE,
        account + 8,
        account + 8 + 0x21274,
        4
    ));
}

#[cfg(windows)]
#[test]
#[ignore = "requires a loaded PC 3.1.1.0 character with editable glory and clan rows"]
fn live_account_preflight_read_only() {
    let pid = std::env::var("NIOH3_READ_ONLY_PID")
        .unwrap()
        .parse()
        .unwrap();
    let m = crate::ReadOnlyProcess::open(pid, "Nioh3.exe", None).unwrap();
    let build = PlayerBuild::Pc30101;
    let ModuleSnapshot::Clans(table) = read_module(&m, build, ResourceModule::Clans).unwrap()
    else {
        unreachable!()
    };
    let mut checked = 0;
    for row in table.clans.iter().filter(|row| row.editable) {
        let before = read_for_edit(&m, build, ResourceModule::Clans, row.id).unwrap();
        let (value, patches) = (0..=9)
            .find_map(|v| {
                before
                    .plan("clan_rank", row.id, v)
                    .ok()
                    .map(|(_, p)| (v, p))
            })
            .unwrap();
        assert!(m.check_private_data(patches[0].address, 8).is_err());
        guard_patch(
            &m,
            &before,
            &patches[0],
            row.id,
            value,
            Dispatch::NotAttempted,
        )
        .unwrap();
        checked += 1;
    }
    assert!(checked > 0);
    let before = read_for_edit(&m, build, ResourceModule::Glory, 0).unwrap();
    let (value, patches) = (0..=1)
        .find_map(|v| before.plan("glory", 0, v).ok().map(|(_, p)| (v, p)))
        .unwrap();
    assert!(m.check_private_data(patches[0].address, 4).is_err());
    guard_patch(&m, &before, &patches[0], 0, value, Dispatch::NotAttempted).unwrap();
    println!("Checked {checked} clan slots and both glory pages without a writer");
}
