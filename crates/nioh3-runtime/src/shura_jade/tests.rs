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
    let m = Memory::for_build(PlayerBuild::Pc30002);
    for (rva, bytes) in SITES {
        m.put(BASE + rva, &bytes);
    }
    m.put(BASE + SPEND_LOOP_RVA, &SPEND_LOOP);
    m.put(BASE + STAT_GLOBAL, &MANAGER.to_le_bytes());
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
    let (offset, stride, _) = crate::pc30001::Container::Held.layout();
    let record_address = crate::prestige::test_fixture::m_data(PlayerBuild::Pc30002)
        + offset
        + (SLOT * stride) as u64;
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
    let (_, patches) = before.plan(edit).unwrap();
    let patch = &patches[0];
    assert_eq!(patch.address, TABLE + 0x1990);
    assert_eq!(patch.before, 257u64.to_le_bytes());
    assert_eq!(patch.after, 260u64.to_le_bytes());
    assert!(target_still_matches(&m, &before, patch).unwrap());

    let replacement = TABLE + 0x5000;
    m.put(
        replacement + 0x10,
        &m.read(TABLE + 0x10, STAT_COUNT * 8).unwrap(),
    );
    m.put(MANAGER, &replacement.to_le_bytes());
    assert!(!target_still_matches(&m, &before, patch).unwrap());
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
    let (_, patches) = before.plan(Edit::CountA(210)).unwrap();
    m.put(NODE + 0x18, &211u32.to_le_bytes());
    assert!(!target_still_matches(&m, &before, &patches[0]).unwrap());
    m.put(NODE + 0x18, &210u32.to_le_bytes());
    let replacement = NODE + 0x40;
    m.put(replacement, &m.read(NODE, 16).unwrap());
    m.put(replacement + 0x10, &0x67f9u32.to_le_bytes());
    m.put(replacement + 0x18, &210u32.to_le_bytes());
    m.put(SENTINEL, &replacement.to_le_bytes());
    m.put(SENTINEL + 8, &replacement.to_le_bytes());
    assert!(!target_still_matches(&m, &before, &patches[0]).unwrap());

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
