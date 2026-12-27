#![allow(clippy::unwrap_used)]
use super::*;
#[cfg(test)]
use crate::player_resources::test_fixture::Writer;
use crate::player_resources::test_fixture::{Memory, BASE, OWNER};

const MANAGER: u64 = 0x320000000;
const TABLE: u64 = 0x320010000;
const SENTINEL: u64 = 0x320020000;
const NODE: u64 = 0x320020100;
const SLOT: usize = 173;
pub fn fixture() -> Memory {
    fixture_for(PlayerBuild::Pc30002)
}

pub fn fixture_for(build: PlayerBuild) -> Memory {
    let offsets = ShuraOffsets::for_build(build).unwrap();
    let m = Memory::for_build(build);
    for &(rva, bytes) in offsets.sites {
        m.put(BASE + rva, &bytes);
    }
    if let Some((rva, bytes)) = offsets.merchant_spent_site {
        m.put(BASE + rva, &bytes);
    }
    m.put(BASE + offsets.spend_loop_rva, &SPEND_LOOP);
    m.put(BASE + offsets.stat_global, &MANAGER.to_le_bytes());
    m.put(MANAGER, &TABLE.to_le_bytes());
    m.put(MANAGER + 0x1990, &0u64.to_le_bytes());
    m.put(TABLE + 0x10, &vec![0; STAT_COUNT * 8]);
    m.put(TABLE + 0x1990, &257u64.to_le_bytes());
    m.put(OWNER + SPEND_MAP_OFFSET + 8, &SENTINEL.to_le_bytes());
    m.put(OWNER + SPEND_MAP_OFFSET + 0x10, &1u64.to_le_bytes());
    m.put(SENTINEL, &NODE.to_le_bytes());
    m.put(SENTINEL + 8, &NODE.to_le_bytes());
    m.put(NODE, &SENTINEL.to_le_bytes());
    m.put(NODE + 8, &SENTINEL.to_le_bytes());
    m.put(NODE + 0x10, &0x67f9u32.to_le_bytes());
    m.put(NODE + 0x18, &210u32.to_le_bytes());
    m.put(OWNER + 0x5e70, &260u32.to_le_bytes());
    m.put(OWNER + 0x5e74, &[0]);
    m.put(OWNER + 0x5e78, &231u32.to_le_bytes());
    if let Some(offset) = offsets.merchant_spent_offset {
        m.put(OWNER + offset, &30u32.to_le_bytes());
    }
    let (offset, stride, _) = crate::pc30001::Container::Held.layout();
    let record_address =
        crate::prestige::test_fixture::m_data(build) + offset + (SLOT * stride) as u64;
    let mut record = [0; ITEM_RECORD_BYTES];
    record[..2].copy_from_slice(&ITEM_ID);
    record[4..8].copy_from_slice(&25u32.to_le_bytes());
    record[0x18..0x1c].copy_from_slice(&0x20_0000u32.to_le_bytes());
    m.put(record_address, &record);
    m
}

#[test]
fn each_edit_verifies_only_owned_fields_and_preserves_notification() {
    let m = fixture();
    let read = || snapshot(&m, PlayerBuild::Pc30002).unwrap();
    for (edit, writes) in [
        (Edit::Quantity(9999), 1),
        (Edit::CountA(u32::MAX), 1),
        (Edit::CountA(210), 1),
        (Edit::CountB(65), 1),
        (Edit::Stat(u64::MAX), 1),
    ] {
        let before = read();
        let (after, _) = before.plan(edit).unwrap();
        let mut writer = Writer::new(&m);
        assert!(matches!(
            apply(&m, &mut writer, &before, edit),
            LiveEditOutcome::Verified
        ));
        assert_eq!(writer.writes.len(), writes);
        assert_eq!(read(), after);
    }
    let result = read();
    assert_eq!(result.notification_pending, Some(false));
    assert_eq!(
        (result.quantity, result.count_a, result.count_b, result.stat),
        (Some(9999), 210, 65, u64::MAX)
    );
}

#[test]
fn mismatched_identity_and_partial_write_fail_closed() {
    let m = fixture();
    let before = snapshot(&m, PlayerBuild::Pc30002).unwrap();
    let mut writer = Writer::new(&m);
    writer.birth += 1;
    assert!(matches!(
        apply(&m, &mut writer, &before, Edit::CountA(0x1234)),
        LiveEditOutcome::Rejected(_)
    ));
    assert!(writer.writes.is_empty());
    writer.birth -= 1;
    writer.fail_at = Some(1);
    assert!(matches!(
        apply(&m, &mut writer, &before, Edit::CountA(0x1234)),
        LiveEditOutcome::Uncertain(_)
    ));
    assert_eq!(writer.writes.len(), 1);
    let after = snapshot(&m, PlayerBuild::Pc30002).unwrap();
    assert_eq!(after.count_a, 0x134);
    assert_eq!(after.notification_pending, Some(false));
    assert!(snapshot(&m, PlayerBuild::Pc202).is_err());
    m.put(BASE + STAT_GLOBAL, &1u64.to_le_bytes());
    assert!(snapshot(&m, PlayerBuild::Pc30002).is_err());
}

#[test]
fn stat_targets_the_table_and_rejects_a_replaced_root() {
    let m = fixture();
    let before = snapshot(&m, PlayerBuild::Pc30002).unwrap();
    assert_eq!(before.stat, 257);
    let edit = Edit::Stat(260);
    let (next, patches) = before.plan(edit).unwrap();
    let patch = &patches[0];
    assert_eq!(patch.address, TABLE + 0x1990);
    assert_eq!(patch.before, 257u64.to_le_bytes());
    assert_eq!(patch.after, 260u64.to_le_bytes());
    assert!(target_still_matches(&m, &before, &next, &[], &patches, edit).unwrap());

    let replacement = TABLE + 0x5000;
    m.put(
        replacement + 0x10,
        &m.read(TABLE + 0x10, STAT_COUNT * 8).unwrap(),
    );
    m.put(MANAGER, &replacement.to_le_bytes());
    assert!(!target_still_matches(&m, &before, &next, &[], &patches, edit).unwrap());
    let mut writer = Writer::new(&m);
    assert!(matches!(
        apply(&m, &mut writer, &before, edit),
        LiveEditOutcome::Rejected(_)
    ));
    assert!(writer.writes.is_empty());

    m.put(MANAGER, &TABLE.to_le_bytes());
    assert_eq!(
        apply(&m, &mut writer, &before, edit),
        LiveEditOutcome::Verified
    );
    assert_eq!(snapshot(&m, PlayerBuild::Pc30002).unwrap().stat, 260);
    assert_eq!(m.read(MANAGER + 0x1990, 8).unwrap(), [0; 8]);
    assert_eq!(m.read(TABLE + 0x1990, 8).unwrap(), 260u64.to_le_bytes());
    m.put(MANAGER, &[0; 8]);
    assert!(snapshot(&m, PlayerBuild::Pc30002).is_err());
    m.put(MANAGER, &(TABLE + 0x8000).to_le_bytes());
    assert!(snapshot(&m, PlayerBuild::Pc30002).is_err());
}

#[test]
fn budget_requires_the_reviewed_spend_ledger() {
    let m = fixture();
    let before = snapshot(&m, PlayerBuild::Pc30002).unwrap();
    assert_eq!(before.paid(), Some(210));
    assert!(before.plan(Edit::CountA(209)).is_err());
    assert!(before.plan(Edit::CountA(210)).is_ok());
    assert!(before.plan(Edit::CountB(10000)).is_err());
    assert!(before.plan(Edit::Quantity(25)).is_err());
    assert!(before.plan(Edit::Stat(257)).is_err());
    let edit = Edit::CountA(210);
    let (next, patches) = before.plan(edit).unwrap();
    m.put(NODE + 0x18, &211u32.to_le_bytes());
    assert!(!target_still_matches(&m, &before, &next, &[], &patches, edit).unwrap());
    m.put(NODE + 0x18, &210u32.to_le_bytes());
    let replacement = NODE + 0x40;
    m.put(replacement, &m.read(NODE, 16).unwrap());
    m.put(replacement + 0x10, &0x67f9u32.to_le_bytes());
    m.put(replacement + 0x18, &210u32.to_le_bytes());
    m.put(SENTINEL, &replacement.to_le_bytes());
    m.put(SENTINEL + 8, &replacement.to_le_bytes());
    assert!(!target_still_matches(&m, &before, &next, &[], &patches, edit).unwrap());

    m.put(BASE + SPEND_LOOP_RVA, &[0; SPEND_LOOP.len()]);
    assert!(snapshot(&m, PlayerBuild::Pc30002).unwrap().paid().is_none());
    m.put(BASE + SPEND_LOOP_RVA, &SPEND_LOOP);
    m.put(replacement, &replacement.to_le_bytes());
    let unresolved = snapshot(&m, PlayerBuild::Pc30002).unwrap();
    assert_eq!(unresolved.paid(), None);
    assert!(unresolved.plan(Edit::CountA(300)).is_err());
    let mut writer = Writer::new(&m);
    assert_eq!(
        apply(&m, &mut writer, &unresolved, Edit::Quantity(0)),
        LiveEditOutcome::Verified
    );
    let after = snapshot(&m, PlayerBuild::Pc30002).unwrap();
    assert_eq!(after.quantity, Some(0));
    assert_eq!((after.count_a, after.count_b, after.stat), (260, 231, 257));
    assert_eq!(after.notification_pending, Some(false));
}

#[test]
fn gain_orders_writes_and_skips_an_already_pending_notification() {
    let m = fixture();
    for expected in [5, 4] {
        let before = snapshot(&m, PlayerBuild::Pc30002).unwrap();
        let (after, patches) = before.plan(Edit::Gain(7)).unwrap();
        let addresses = [
            before.stack_address.unwrap(),
            OWNER + 0x5e70,
            OWNER + 0x5e78,
            TABLE + 0x1990,
            OWNER + 0x5e74,
        ];
        assert_eq!(
            patches
                .iter()
                .map(|patch| patch.address)
                .collect::<Vec<_>>(),
            addresses[..expected]
        );
        let mut writer = Writer::new(&m);
        assert_eq!(
            apply(&m, &mut writer, &before, Edit::Gain(7)),
            LiveEditOutcome::Verified
        );
        assert_eq!(writer.writes.len(), expected);
        assert_eq!(snapshot(&m, PlayerBuild::Pc30002).unwrap(), after);
        assert_eq!(
            (after.quantity, after.count_a, after.count_b, after.stat),
            (
                before.quantity.map(|n| n + 7),
                before.count_a + 7,
                before.count_b + 7,
                before.stat + 7
            )
        );
    }
}

#[test]
fn gain_stops_at_each_failed_write_and_on_immediate_readback_mismatch() {
    for step in 0..5 {
        let m = fixture();
        let before = snapshot(&m, PlayerBuild::Pc30002).unwrap();
        let mut writer = Writer::new(&m);
        writer.fail_at = Some(step + 1);
        assert!(matches!(
            apply(&m, &mut writer, &before, Edit::Gain(7)),
            LiveEditOutcome::Uncertain(_)
        ));
        assert_eq!(writer.writes.len(), step + 1);
        if step < 4 {
            assert_eq!(word::<1>(&m, OWNER + 0x5e74).unwrap(), [0]);
        }
    }
    let m = fixture();
    let before = snapshot(&m, PlayerBuild::Pc30002).unwrap();
    let mut writer = Writer::new(&m);
    writer.drop_write = true;
    assert!(matches!(
        apply(&m, &mut writer, &before, Edit::Gain(7)),
        LiveEditOutcome::Uncertain(_)
    ));
    assert_eq!(writer.writes.len(), 1);
}

#[test]
fn gain_rechecks_the_entire_prefix_and_suffix_at_every_dispatch() {
    use crate::inventory::InventoryProcess;
    use std::cell::Cell;

    struct ChangeAt<'a> {
        memory: &'a Memory,
        check: Cell<usize>,
        trigger: usize,
        address: u64,
    }

    impl InventoryMemory for ChangeAt<'_> {
        fn module_base(&self) -> u64 {
            self.memory.module_base()
        }
        fn process(&self) -> InventoryProcess {
            self.memory.process()
        }
        fn read(&self, address: u64, size: usize) -> Result<Vec<u8>, RuntimeError> {
            self.memory.read(address, size)
        }
        fn recheck_creation_filetime(&self) -> Result<u64, RuntimeError> {
            let check = self.check.get();
            self.check.set(check + 1);
            if check == self.trigger {
                self.memory.put(self.address, &[2]);
            }
            self.memory.recheck_creation_filetime()
        }
    }

    for step in 0..5 {
        for prefix in [false, true] {
            let m = fixture();
            let before = snapshot(&m, PlayerBuild::Pc30002).unwrap();
            let address = if prefix && step > 0 {
                // Change metadata alongside the written count, keeping the count bytes.
                before.stack_address.unwrap() + 0x1c
            } else {
                // Change the final suffix byte before any earlier field can be dispatched.
                OWNER + 0x5e74
            };
            let memory = ChangeAt {
                memory: &m,
                check: Cell::new(0),
                trigger: 2 * step + 1,
                address,
            };
            let mut writer = Writer::new(&m);
            let result = apply(&memory, &mut writer, &before, Edit::Gain(7));
            if step == 0 {
                assert!(matches!(result, LiveEditOutcome::Rejected(_)));
            } else {
                assert!(matches!(result, LiveEditOutcome::Uncertain(_)));
            }
            assert_eq!(writer.writes.len(), step);
            assert!(writer
                .writes
                .iter()
                .all(|(address, _)| *address != OWNER + 0x5e74));
        }
    }
}

#[test]
fn gain_preserves_each_field_changed_during_intent_persistence() {
    for build in [PlayerBuild::Pc30101, PlayerBuild::Pc30002] {
        for step in 0..5 {
            let memory = fixture_for(build);
            let reviewed = snapshot(&memory, build).unwrap();
            let (_, patches) = reviewed.plan(Edit::Gain(7)).unwrap();
            let patch = &patches[step];
            let mut changed = patch.before.clone();
            changed[0] ^= 0x40;
            assert_ne!(changed, patch.after);
            let mut writer = Writer::new(&memory);
            let mut attempted = 0;
            let mut confirmed = 0;
            let result = apply_with_progress(
                &memory,
                &mut writer,
                &reviewed,
                Edit::Gain(7),
                &mut |progress| {
                    match progress {
                        WriteProgress::Attempting(n) => {
                            attempted = n;
                            if n == step + 1 {
                                memory.put(patch.address, &changed);
                            }
                        }
                        WriteProgress::Confirmed(n) => confirmed = n,
                    }
                    Ok(())
                },
            );
            assert_eq!(writer.writes.len(), step, "{build:?} patch {step}");
            assert_eq!((attempted, confirmed), (step + 1, step));
            assert_eq!(memory.read(patch.address, changed.len()).unwrap(), changed);
            if step == 0 {
                assert!(matches!(result, LiveEditOutcome::Rejected(_)));
            } else {
                assert!(matches!(result, LiveEditOutcome::Uncertain(_)));
            }
        }
    }
}

#[test]
fn gain_stops_when_intent_persistence_overlaps_a_change_to_the_prefix() {
    let memory = fixture();
    let reviewed = snapshot(&memory, PlayerBuild::Pc30002).unwrap();
    let mut writer = Writer::new(&memory);
    let mut confirmed = 0;
    let result = apply_with_progress(
        &memory,
        &mut writer,
        &reviewed,
        Edit::Gain(7),
        &mut |progress| {
            match progress {
                WriteProgress::Attempting(5) => memory.put(OWNER + 0x5e70, &268u32.to_le_bytes()),
                WriteProgress::Confirmed(count) => confirmed = count,
                WriteProgress::Attempting(_) => {}
            }
            Ok(())
        },
    );
    assert_eq!(confirmed, 4);
    assert_eq!(writer.writes.len(), 4);
    assert!(matches!(result, LiveEditOutcome::Uncertain(_)));
    let actual = snapshot(&memory, PlayerBuild::Pc30002).unwrap();
    assert_eq!(actual.count_a, 268);
    assert_eq!(actual.notification_pending, Some(false));
}

#[test]
fn pc30101_merchant_spent_enforces_underflow_cap_and_target_match() {
    let build = PlayerBuild::Pc30101;
    let memory = fixture_for(build);
    let reviewed = snapshot(&memory, build).unwrap();
    assert_eq!(reviewed.build(), build);
    assert_eq!(reviewed.paid(), Some(210));
    assert_eq!(reviewed.merchant_spent, 30);
    // Total spent = 210 + 30 = 240: CountA(239) fails, CountA(240) succeeds.
    assert!(reviewed.plan(Edit::CountA(239)).is_err());
    assert!(reviewed.plan(Edit::CountA(240)).is_ok());

    // Mutating merchant_spent invalidates snapshot ID and target_still_matches.
    let edit = Edit::CountA(240);
    let (next, patches) = reviewed.plan(edit).unwrap();
    memory.put(OWNER + 0x5e7c, &31u32.to_le_bytes());
    let changed = snapshot(&memory, build).unwrap();
    assert_ne!(changed.id(), reviewed.id());
    assert!(!target_still_matches(&memory, &reviewed, &next, &[], &patches, edit).unwrap());
    memory.put(OWNER + 0x5e7c, &30u32.to_le_bytes());

    let mut writer = Writer::new(&memory);
    assert_eq!(
        apply(&memory, &mut writer, &reviewed, Edit::Gain(5)),
        LiveEditOutcome::Verified
    );
    let after = snapshot(&memory, build).unwrap();
    assert_eq!(after.count_a, 265);
    assert_eq!(after.merchant_spent, 30);

    // Merchant-spent adder signature mismatch fails closed.
    memory.put(BASE + PC30101_MERCHANT_SPENT_SITE.0, &[0]);
    assert!(snapshot(&memory, build).is_err());
}
