#![allow(clippy::unwrap_used)]
use super::*;
#[cfg(test)]
use crate::player_resources::test_fixture::Writer;
use crate::player_resources::test_fixture::{Memory, BASE, OWNER};

const TABLE: u64 = 0x320000000;
const SLOT: usize = 173;
pub fn fixture() -> Memory {
    let m = Memory::for_build(PlayerBuild::Pc30002);
    for (rva, bytes) in SITES {
        m.put(BASE + rva, &bytes);
    }
    m.put(BASE + STAT_GLOBAL, &TABLE.to_le_bytes());
    m.put(TABLE + 0x10, &vec![0; STAT_COUNT * 8]);
    m.put(OWNER + 0x5e70, &0u32.to_le_bytes());
    m.put(OWNER + 0x5e74, &[0]);
    m.put(OWNER + 0x5e78, &12u32.to_le_bytes());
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
fn each_edit_verifies_only_owned_fields_and_preserves_unlock() {
    let m = fixture();
    let read = || snapshot(&m, PlayerBuild::Pc30002).unwrap();
    for (edit, writes) in [
        (Edit::Quantity(9999), 1),
        (Edit::CountA(u32::MAX), 2),
        (Edit::CountA(0), 1),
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
    assert!(result.unlocked);
    assert_eq!(
        (result.quantity, result.count_a, result.count_b, result.stat),
        (Some(9999), 0, 65, u64::MAX)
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
    assert_eq!(after.count_a, 0x34);
    assert!(!after.unlocked);
    assert!(snapshot(&m, PlayerBuild::Pc202).is_err());
    m.put(BASE + STAT_GLOBAL, &1u64.to_le_bytes());
    assert!(snapshot(&m, PlayerBuild::Pc30002).is_err());
}
