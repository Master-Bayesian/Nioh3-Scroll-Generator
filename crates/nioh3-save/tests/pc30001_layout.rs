//! PC 3.00.01 uses the same total length as legacy saves. The header, both
//! version words, framed arrays and native checksum carry distinct evidence.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use nioh3_save::character::{self, ItemContainer, ItemQuantityBounds, ITEM_RECORD_BYTES};
use nioh3_save::layout::{SCROLL_RECORD_BYTES, SCROLL_SLOT_COUNT};
use nioh3_save::user_layout::{PC30001_REVISION, PC30101_REVISION};
use nioh3_save::{
    patch_user_checksum, CharacterEdit, DecryptedSave, SaveInventory, UserLayout,
    EQUIPMENT_GROUP_OFFSET, SCROLL_GROUP_OFFSET, USER_SAVE_BYTES, USER_SAVE_MAGIC,
};
use std::path::Path;

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn fixture() -> Vec<u8> {
    let mut buf = vec![0u8; USER_SAVE_BYTES];
    buf[..6].copy_from_slice(USER_SAVE_MAGIC);
    for (offset, n) in [
        (8, PC30001_REVISION),
        (0x15c, PC30001_REVISION),
        (0x14, 0x0110_0001),
        (0x18, 0x158),
        (0x1c, 0x90_0058),
        (0x36e4be, 0xad86_91ab),
        (0x36e4c2, 4),
        (0x36e4c6, 201),
        (0x36e4ca, 0x7bf6_f8b4),
        (0x36e4ce, 8),
        (0x36e4d2, 9999),
    ] {
        put(&mut buf, offset, n);
    }
    for (off, tag, len) in [
        (0x176f6e, 0xd73a_7c7f, 92800),
        (0x270306, 0x938a_61dd, 600000),
        (0x302ad2, 0xe255_e585, 348000),
        (0x357a3e, 0x7e3d_5d38, 92800),
    ] {
        put(&mut buf, off - 12, tag);
        put(&mut buf, off - 8, len + 4);
        put(&mut buf, off - 4, len);
    }
    put(&mut buf, 0x176f6e, 0xe604);
    put(&mut buf, 0x176f6e + 399 * 232, 0xdd82);
    put(&mut buf, 0x270306 + 2499 * 240, 0xc171);
    put(&mut buf, 0x302ad2, 0x5e7);
    put(&mut buf, 0x357a3e + 399 * 232, 0x5e7);
    patch_user_checksum(&mut buf).unwrap();
    buf
}

#[test]
fn reads_and_reports_use_the_same_offsets() {
    let data = fixture();
    let save = DecryptedSave::new(data).unwrap();
    assert_eq!(save.layout(), UserLayout::Pc30001);
    let inv = SaveInventory::load(Path::new("42/SAVEDATA01/SAVEDATA.BIN"), save, false).unwrap();
    assert_eq!(inv.scroll_entries(true).len(), 2);
    assert_eq!(inv.empty_slots.len(), 398);
    assert_eq!(inv.entry(0).unwrap().record_offset, 0x176f6e);
    assert_eq!(inv.entry(399).unwrap().record_offset, 0x176f6e + 399 * 232);
    assert!(inv.entry(400).is_err());
    assert_eq!(
        inv.template_record_for_playthrough(4)
            .unwrap()
            .record_type(),
        0xdd82
    );
    let synth5 = inv.template_record_for_playthrough(5).unwrap();
    assert_eq!(synth5.record_type(), 0xd523);
    assert_eq!(synth5.as_bytes()[0x0E], 0);
    assert_eq!(synth5.as_bytes()[0x18] & 0x04, 0);
    assert_eq!(synth5.as_bytes()[0x1A] & 0x02, 0);
    let b = inv.decrypted().as_bytes();
    assert_eq!(
        character::equipment_fields(character::equipment_record(b, 2499).unwrap())
            .unwrap()
            .item_id,
        0xc171
    );
    assert!(character::equipment_record(b, 2500).is_err());
    assert_eq!(character::equipment_counters(b).unwrap(), (201, 9999));
    for c in ItemContainer::ALL {
        assert_eq!(
            character::item_region(b, c).unwrap().len(),
            c.slots() * ITEM_RECORD_BYTES
        );
        assert!(character::item_record(b, c, c.slots()).is_err());
    }
}

#[test]
fn revisions_and_all_frames_fail_closed() {
    let mut b = fixture();
    for at in [
        8, 0x15c, 0x14, 0x18, 0x1c, 0x176f62, 0x176f66, 0x176f6a, 0x2702fa, 0x2702fe, 0x270302,
        0x302ac6, 0x302aca, 0x302ace, 0x357a32, 0x357a36, 0x357a3a, 0x36e4be, 0x36e4c2, 0x36e4ca,
        0x36e4ce,
    ] {
        b[at] ^= 1;
        assert!(
            UserLayout::detect(&b).is_err(),
            "accepted changed header at {at:#x}"
        );
        b[at] ^= 1;
    }
    assert!(UserLayout::detect(&b[..USER_SAVE_BYTES - 1]).is_err());
    for marker in [0, 0x0202_0000, 0x0300_0002, 0x0400_0000] {
        put(&mut b, 8, marker);
        put(&mut b, 0x15c, marker);
        assert!(UserLayout::detect(&b).is_err());
    }
}

#[test]
fn checksum_damage_cannot_be_silently_normalized() {
    let mut b = fixture();
    b[0x176f6e + 32] ^= 1;
    assert!(UserLayout::detect(&b).is_ok());
    assert!(DecryptedSave::new(b).is_err());
}

#[test]
fn item_and_equipment_changes_cannot_land_in_the_old_region() {
    let b = fixture();
    let mut gear = character::equipment_record(&b, 2499).unwrap().to_vec();
    let g0 = gear.clone();
    gear[24] ^= 4;
    let mut edits = vec![CharacterEdit::Equipment {
        slot_index: 2499,
        expected_original: g0,
        replacement: gear,
    }];
    for (container, slot_index) in [(ItemContainer::Held, 0), (ItemContainer::Storage, 399)] {
        let x = character::item_record(&b, container, slot_index).unwrap();
        let bounds = match container {
            ItemContainer::Held => ItemQuantityBounds::Held { carry_cap: Some(8) },
            ItemContainer::Storage => ItemQuantityBounds::Storage,
        };
        edits.push(CharacterEdit::Item {
            container,
            slot_index,
            expected_original: x.to_vec(),
            replacement: character::patch_item_quantity(x, 7, bounds).unwrap(),
        });
    }
    let (changed, _) = character::apply_character_edits(&b, &edits).unwrap();
    let diff: Vec<_> = b
        .iter()
        .zip(changed.iter())
        .enumerate()
        .filter_map(|(i, (x, y))| (x != y).then_some(i))
        .collect();
    assert_eq!(
        diff,
        [
            0x270306 + 2499 * 240 + 24,
            0x302ad2 + 4,
            0x357a3e + 399 * 232 + 4
        ]
    );
    assert_ne!(diff[0], EQUIPMENT_GROUP_OFFSET + 2499 * 240 + 24);
}

#[test]
fn insert_uses_target_geometry_and_rewrites_checksum() {
    let b = fixture();
    let record = &b[0x176f6e..0x176f6e + SCROLL_RECORD_BYTES];
    let (changed, report) = nioh3_save::insert_scroll_record(&b, 1, record).unwrap();
    assert_eq!(report.record_offset, 0x176f6e + 232);
    assert_eq!(
        &b[SCROLL_GROUP_OFFSET..SCROLL_GROUP_OFFSET + 232],
        &changed[SCROLL_GROUP_OFFSET..SCROLL_GROUP_OFFSET + 232]
    );
    assert_eq!(
        DecryptedSave::new(changed).unwrap().raw_record(1).unwrap(),
        record
    );
    assert!(nioh3_save::insert_scroll_record(&b, SCROLL_SLOT_COUNT, record).is_err());
}

#[test]
fn difficulty_is_not_the_legacy_category_index() {
    let rows = [
        (0x1e82, 1),
        (0x516d, 2),
        (0xe604, 3),
        (0xdd82, 4),
        (0xd523, 4),
    ];
    for (kind, expected) in rows {
        assert_eq!(UserLayout::Pc30001.difficulty(kind), Some(expected));
    }
    assert_eq!(UserLayout::Legacy.difficulty(0xd523), Some(5));
    assert_eq!(UserLayout::Pc30001.difficulty(0xabcd), None);
}

const SENDER: u64 = 0x0110_0001_0000_0031;
const RECIPIENT: u64 = 0x0110_0001_0000_0042;
const FRIEND: u64 = 0x0110_0001_0000_0053;

fn put_owner(clear: &mut [u8], slot: usize, id: u64) {
    let pos = 0x176f6e + 232 * slot;
    clear[pos + 2..pos + 4].copy_from_slice(&((id >> 48) as u16).to_le_bytes());
    clear[pos + 4..pos + 6].copy_from_slice(&((id >> 32) as u16).to_le_bytes());
    put(clear, pos + 20, id as u32);
}

fn owned_fixture() -> Vec<u8> {
    let mut data = fixture();
    data[16..24].copy_from_slice(&SENDER.to_le_bytes());
    for (slot, kind, owner, revision) in [
        (0, 0xe604, SENDER, 1),
        (1, 0xd523, FRIEND, 2),
        (2, 0, SENDER, 0),
        (399, 0xdd82, SENDER, 2),
    ] {
        let pos = 0x176f6e + 232 * slot;
        put(&mut data, pos, kind);
        data[pos + 15] = revision;
        put_owner(&mut data, slot, owner);
    }
    patch_user_checksum(&mut data).unwrap();
    data
}

#[test]
fn resign_on_pc3_changes_only_owned_occupied_records_and_checksum() {
    use nioh3_save::{decrypt_container, encrypt_container, resign::resign_for_layout};
    let mut expected = owned_fixture();
    let source = encrypt_container(&expected).unwrap();
    let no_change = resign_for_layout(&source, SENDER, UserLayout::Pc30001).unwrap();
    assert_eq!(no_change.rebound_scrolls, 0);
    assert_eq!(decrypt_container(&no_change.container).unwrap(), expected);
    let result = resign_for_layout(&source, RECIPIENT, UserLayout::Pc30001).unwrap();
    assert_eq!(result.from_account, SENDER);
    assert_eq!(result.rebound_scrolls, 2);
    expected[16..24].copy_from_slice(&RECIPIENT.to_le_bytes());
    for slot in [0, 399] {
        put_owner(&mut expected, slot, RECIPIENT);
    }
    patch_user_checksum(&mut expected).unwrap();
    let actual = DecryptedSave::from_container(&result.container).unwrap();
    assert_eq!(actual.as_bytes(), expected);
    let reverse = resign_for_layout(&result.container, SENDER, UserLayout::Pc30001).unwrap();
    assert_eq!(
        decrypt_container(&reverse.container).unwrap(),
        owned_fixture()
    );
}

#[test]
fn resign_on_pc3_refuses_mismatched_layout_bad_owner_corruption_and_unknown_records() {
    use nioh3_save::{encrypt_container, resign::resign_for_layout};
    let mut data = owned_fixture();
    let source = encrypt_container(&data).unwrap();
    assert!(resign_for_layout(&source, RECIPIENT, UserLayout::Legacy).is_err());
    assert!(resign_for_layout(&source, 42, UserLayout::Pc30001).is_err());
    let mut bad = data.clone();
    bad[0x2000] ^= 1;
    assert!(resign_for_layout(
        &encrypt_container(&bad).unwrap(),
        RECIPIENT,
        UserLayout::Pc30001
    )
    .is_err());
    data[0x176f6e + 15] = 3;
    patch_user_checksum(&mut data).unwrap();
    assert!(resign_for_layout(
        &encrypt_container(&data).unwrap(),
        RECIPIENT,
        UserLayout::Pc30001
    )
    .is_err());
    data[0x176f6e + 15] = 1;
    data[0x176f6e..0x176f70].copy_from_slice(&0xabcdu16.to_le_bytes());
    patch_user_checksum(&mut data).unwrap();
    assert!(resign_for_layout(
        &encrypt_container(&data).unwrap(),
        RECIPIENT,
        UserLayout::Pc30001
    )
    .is_err());
}

#[test]
fn empty_pc3_save_refuses_synthetic_playthrough_templates() {
    let mut empty = fixture();
    for slot in [0usize, 399] {
        let start = 0x176f6e + slot * 232;
        empty[start..start + 232].fill(0);
    }
    patch_user_checksum(&mut empty).unwrap();
    let save = DecryptedSave::new(empty.clone()).unwrap();
    assert!(matches!(
        SaveInventory::load(Path::new("42/SAVEDATA01/SAVEDATA.BIN"), save, false),
        Err(nioh3_save::SaveReadError::TemplateUnavailable { playthrough: 3 })
    ));
    let save = DecryptedSave::new(empty).unwrap();
    let inv = SaveInventory::load(Path::new("42/SAVEDATA01/SAVEDATA.BIN"), save, true).unwrap();
    assert!(matches!(
        inv.template_record_for_playthrough(4),
        Err(nioh3_save::SaveReadError::TemplateUnavailable { playthrough: 4 })
    ));
    assert!(matches!(
        inv.template_record_for_playthrough(5),
        Err(nioh3_save::SaveReadError::TemplateUnavailable { playthrough: 5 })
    ));

    // A locked/favorited base scroll with nonzero +0x0E synthesizes clean NG4/NG5 templates.
    let mut locked_base = fixture();
    locked_base[0x176f6e + 0x0E] = 0x10;
    locked_base[0x176f6e + 0x18] |= 0x04;
    locked_base[0x176f6e + 0x1A] |= 0x02;
    locked_base[0x176f6e + 399 * 232..0x176f6e + 400 * 232].fill(0);
    patch_user_checksum(&mut locked_base).unwrap();
    let save = DecryptedSave::new(locked_base).unwrap();
    let inv = SaveInventory::load(Path::new("42/SAVEDATA01/SAVEDATA.BIN"), save, false).unwrap();
    for (ng, expected_type) in [(4u8, 0xdd82u16), (5u8, 0xd523u16)] {
        let synth = inv.template_record_for_playthrough(ng).unwrap();
        assert_eq!(synth.record_type(), expected_type);
        assert_eq!(synth.as_bytes()[0x0E], 0);
        assert_eq!(synth.as_bytes()[0x18] & 0x04, 0);
        assert_eq!(synth.as_bytes()[0x1A] & 0x02, 0);
    }
}

fn jade_fixture(slot: usize, stat_array: usize) -> Vec<u8> {
    let mut data = fixture();
    let held = UserLayout::Pc30001.item_start(ItemContainer::Held) + slot * ITEM_RECORD_BYTES;
    put(&mut data, held, 0x6a7f);
    put(&mut data, held + 4, 19);
    put(&mut data, held + 0x18, character::ITEM_WIDE_COUNT_FLAG);
    let counter = 0x43_a689;
    let ledger = counter - 372;
    put(&mut data, ledger, 0xfb55_cef0);
    put(&mut data, ledger + 4, 364);
    put(&mut data, ledger + 8, 10);
    for (index, key) in [0x67f9, 0x5f35, 0x0360, 0xfd37, 0x3b1e, 0x59e5, 0, 0, 0, 0]
        .into_iter()
        .enumerate()
    {
        let row = ledger + 12 + index * 36;
        for (column, (tag, value)) in [
            (0x388f_86a2, key),
            (0x1274_ac5c, if index == 0 { 1 } else { 0 }),
            (0xc848_2764, if index == 0 { 30 } else { 0 }),
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut data, row + 12 * column, tag);
            put(&mut data, row + 12 * column + 4, 4);
            put(&mut data, row + 12 * column + 8, value);
        }
    }
    for (delta, word) in [
        (0, 0xd0b5_55fa),
        (4, 4),
        (8, 80),
        (12, 0x85c4_fdb4),
        (16, 1),
        (21, 0x6291_8096),
        (25, 4),
        (29, 81),
    ] {
        put(&mut data, counter + delta, word);
    }
    for (delta, word) in [(0, 0x36f6_c11e), (4, 0x1c24), (8, 0x384)] {
        put(&mut data, stat_array + delta, word);
    }
    patch_user_checksum(&mut data).unwrap();
    data
}

#[test]
fn shura_jade_reads_shifted_stat_arrays_and_rejects_corrupt_or_ambiguous_tlvs() {
    use nioh3_save::shura_jade::{snapshot, Edit};
    for (slot, stat) in [(3, 0x12_be75), (1499, 0x11_47aa)] {
        let data = jade_fixture(slot, stat);
        let before = snapshot(&data).unwrap();
        assert_eq!(
            (
                before.quantity,
                before.count_a,
                before.notification_pending,
                before.paid,
                before.count_b,
                before.stat
            ),
            (Some(19), 80, Some(false), Some(30), 81, Some(0))
        );
        assert!(before.replacement(Edit::Quantity(10_000)).is_err());
        assert!(before.replacement(Edit::CountA(29)).is_err());
        assert!(before.replacement(Edit::Quantity(19)).is_err());
        assert!(before.replacement(Edit::CountB(10000)).is_err());
        let equal_to_spent = before.replacement(Edit::CountA(30)).unwrap();
        assert_eq!(equal_to_spent.notification_pending, Some(false));
        assert_eq!(equal_to_spent.paid, Some(30));
    }
    let stat = 0x12_0315;
    let mut broken = jade_fixture(31, stat);
    put(&mut broken, stat + 8, 0x383);
    assert!(snapshot(&broken).is_err());
    patch_user_checksum(&mut broken).unwrap();
    assert!(snapshot(&broken).is_err());
    put(&mut broken, stat + 8, 0x384);
    put(&mut broken, stat - 0x100, 0x36f6_c11e);
    patch_user_checksum(&mut broken).unwrap();
    assert!(snapshot(&broken).is_err());
    put(&mut broken, stat - 0x100, 0);
    let held = UserLayout::Pc30001.item_start(ItemContainer::Held) + 31 * ITEM_RECORD_BYTES;
    put(&mut broken, held, 0);
    patch_user_checksum(&mut broken).unwrap();
    let unowned = snapshot(&broken).unwrap();
    assert_eq!(unowned.quantity, None);
    assert!(unowned.replacement(Edit::Quantity(1)).is_err());
    assert!(unowned.replacement(Edit::Stat(u64::MAX)).is_ok());
}

#[test]
fn shura_jade_transaction_revalidates_preview_and_retains_exact_backup() {
    use nioh3_save::shura_jade::{snapshot, Edit};
    use nioh3_save::transaction::{ReceiptOutcome, SaveTransactionHost};
    use nioh3_save::{encrypt_container, sha256_hex};

    let root = std::env::temp_dir().join(format!("nioh3-jade-save-{}", std::process::id()));
    let path = root.join("76561198000000123/SAVEDATA00/SAVEDATA.BIN");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let stat_array = 0x12_1001;
    let original = jade_fixture(274, stat_array);
    let source = encrypt_container(&original).unwrap();
    std::fs::write(&path, &source).unwrap();

    let source_hash = sha256_hex(&source);
    let host = SaveTransactionHost::new(&root.join("state"));
    let stale = host
        .plan_shura_jade(&path, &source_hash, Edit::Quantity(90))
        .unwrap();
    let plan = host
        .plan_shura_jade(&path, &source_hash, Edit::Stat(u64::MAX))
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), source);
    let receipt = host.commit(&plan).unwrap();
    assert_eq!(receipt.outcome, ReceiptOutcome::Committed);
    assert_eq!(host.receipt(&plan.plan_id).unwrap().unwrap(), receipt);
    assert!(host.commit(&stale).is_err());
    let backup = host.backup_dir(receipt.backup_id.as_deref().unwrap());
    let has_exact_backup = std::fs::read_dir(backup)
        .unwrap()
        .any(|entry| std::fs::read(entry.unwrap().path()).is_ok_and(|bytes| bytes == source));
    assert!(has_exact_backup);
    let readback = DecryptedSave::from_container(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(snapshot(readback.as_bytes()).unwrap().stat, Some(u64::MAX));
    let mut expected = original;
    let position = stat_array + 12 + 0x330 * 8;
    expected[position..position + 8].copy_from_slice(&u64::MAX.to_le_bytes());
    patch_user_checksum(&mut expected).unwrap();
    assert_eq!(readback.as_bytes(), expected);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn shura_jade_disables_only_budget_edits_when_saved_ledger_is_unresolved() {
    use nioh3_save::shura_jade::{snapshot, Edit};

    let counter = 0x43_a689;
    let ledger = counter - 372;
    let data = jade_fixture(1, 0x12_1001);
    for (at, value) in [
        (ledger, 0),
        (ledger + 4, 365),
        (ledger + 8, 9),
        (ledger + 12 + 36 + 8, 0x67f9),
        (ledger + 12 + 24, 0),
    ] {
        let mut broken = data.clone();
        put(&mut broken, at, value);
        patch_user_checksum(&mut broken).unwrap();
        let before = snapshot(&broken).unwrap();
        assert_eq!(before.paid, None);
        assert!(before.replacement(Edit::CountA(99)).is_err());
        let after = before.replacement(Edit::Quantity(0)).unwrap();
        assert_eq!(after.quantity, Some(0));
        assert_eq!(after.notification_pending, Some(false));
        assert_eq!(
            (after.count_a, after.count_b, after.stat),
            (80, 81, Some(0))
        );
    }
}

#[test]
fn shura_jade_gain_commits_exact_bytes_and_rejects_stale_source() {
    use nioh3_save::shura_jade::{snapshot, Edit};
    use nioh3_save::{encrypt_container, sha256_hex, SaveTransactionHost};

    let root = std::env::temp_dir().join(format!("nioh3-jade-gain-{}", std::process::id()));
    let path = root.join("76561198000000123/SAVEDATA00/SAVEDATA.BIN");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let stat = 0x12_1001;
    let counter = 0x43_a689;
    let held = UserLayout::Pc30001.item_start(ItemContainer::Held) + ITEM_RECORD_BYTES;
    let original = jade_fixture(1, stat);
    let source = encrypt_container(&original).unwrap();
    std::fs::write(&path, &source).unwrap();
    let hash = sha256_hex(&source);
    let host = SaveTransactionHost::new(&root.join("state"));
    let stale = host.plan_shura_jade(&path, &hash, Edit::Gain(3)).unwrap();
    let gain = host.plan_shura_jade(&path, &hash, Edit::Gain(7)).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), source);
    host.commit(&gain).unwrap();
    assert!(host.commit(&stale).is_err());
    assert!(host.plan_shura_jade(&path, &hash, Edit::Gain(1)).is_err());
    let edited = DecryptedSave::from_container(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        snapshot(edited.as_bytes()).unwrap(),
        snapshot(&original)
            .unwrap()
            .replacement(Edit::Gain(7))
            .unwrap()
    );
    let mut expected = original;
    for (offset, value) in [(held + 4, 26), (counter + 8, 87), (counter + 29, 88)] {
        put(&mut expected, offset, value);
    }
    expected[counter + 20] = 1;
    let stat_at = stat + 12 + 0x330 * 8;
    expected[stat_at..stat_at + 8].copy_from_slice(&7u64.to_le_bytes());
    patch_user_checksum(&mut expected).unwrap();
    assert_eq!(edited.as_bytes(), expected);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn shura_jade_gain_rejects_unknown_fields_and_overflow_without_clamping() {
    use nioh3_save::shura_jade::{snapshot, Edit, Snapshot};
    use nioh3_save::SaveReadError;

    let mut data = jade_fixture(1, 0x12_1001);
    data[0x43_a689 + 20] = 2;
    patch_user_checksum(&mut data).unwrap();
    let code = |before: Snapshot, delta| {
        let rejection = before.replacement(Edit::Gain(delta)).unwrap_err();
        let SaveReadError::ShuraJadeGain(error) = rejection else {
            panic!("unexpected rejection: {rejection}");
        };
        error.code()
    };
    let unknown = snapshot(&data).unwrap();
    assert_eq!(code(unknown, 5), "JADE_NOTIFICATION_UNAVAILABLE");
    let before = Snapshot {
        notification_pending: Some(false),
        ..unknown
    };
    for (value, delta, expected) in [
        (before, 0, "JADE_GAIN_DELTA_INVALID"),
        (before, 10_000, "JADE_GAIN_DELTA_INVALID"),
        (
            Snapshot {
                quantity: None,
                ..before
            },
            5,
            "JADE_STACK_ABSENT",
        ),
        (
            Snapshot {
                quantity: Some(9998),
                ..before
            },
            5,
            "JADE_HELD_CAPACITY",
        ),
        (
            Snapshot {
                paid: None,
                ..before
            },
            5,
            "JADE_LEDGER_UNAVAILABLE",
        ),
        (
            Snapshot {
                count_a: 29,
                ..before
            },
            5,
            "JADE_BUDGET_UNDERFLOW",
        ),
        (
            Snapshot {
                stat: None,
                ..before
            },
            5,
            "JADE_STAT_UNAVAILABLE",
        ),
        (
            Snapshot {
                count_a: i32::MAX as u32 + 30,
                ..before
            },
            5,
            "JADE_OVERFLOW",
        ),
        (
            Snapshot {
                count_a: u32::MAX,
                ..before
            },
            5,
            "JADE_OVERFLOW",
        ),
        (
            Snapshot {
                count_b: u32::MAX,
                ..before
            },
            5,
            "JADE_OVERFLOW",
        ),
        (
            Snapshot {
                stat: Some(u64::MAX),
                ..before
            },
            5,
            "JADE_OVERFLOW",
        ),
    ] {
        assert_eq!(code(value, delta), expected);
    }
    let gain = Snapshot {
        quantity: Some(0),
        count_b: 9998,
        ..before
    }
    .replacement(Edit::Gain(5))
    .unwrap();
    assert_eq!(
        (gain.quantity, gain.count_b, gain.notification_pending),
        (Some(5), 10003, Some(true))
    );
}

#[test]
fn pc30101_revision_layout_and_shura_jade_merchant_spent_rules() {
    use nioh3_save::shura_jade::{snapshot, Edit};
    use nioh3_save::SaveReadError;

    let mut data = jade_fixture(3, 0x12_be75);
    put(&mut data, 8, PC30101_REVISION);
    put(&mut data, 0x15c, PC30101_REVISION);
    patch_user_checksum(&mut data).unwrap();
    // UserLayout accepts 0x0301_0001 with identical inventory offsets.
    assert_eq!(UserLayout::detect(&data).unwrap(), UserLayout::Pc30001);
    // Missing 0x23F0_34B1 on 0x0301_0001 fails closed.
    assert!(snapshot(&data).is_err());

    // Place 0x23F0_34B1 right after count_b (0x6291_8096, len 4 -> +33 bytes from counter).
    let counter = 0x43_a689;
    put(&mut data, counter + 33, 0x23f0_34b1);
    put(&mut data, counter + 37, 4);
    put(&mut data, counter + 41, 25); // merchant_spent = 25 (paid = 30 -> total_spent = 55)
    patch_user_checksum(&mut data).unwrap();

    let snap = snapshot(&data).unwrap();
    assert_eq!(snap.merchant_spent, 25);
    assert_eq!(snap.paid, Some(30));
    assert_eq!(snap.count_a, 80);

    // CountA cannot go below paid (30) + merchant_spent (25) = 55.
    assert!(snap.replacement(Edit::CountA(54)).is_err());
    assert_eq!(snap.replacement(Edit::CountA(55)).unwrap().count_a, 55);

    // Gain fails with BudgetUnderflow if count_a < paid + merchant_spent.
    let underflow = nioh3_save::shura_jade::Snapshot {
        count_a: 54,
        ..snap
    };
    assert!(matches!(
        underflow.replacement(Edit::Gain(5)),
        Err(SaveReadError::ShuraJadeGain(
            nioh3_domain::shura_jade::GainError::BudgetUnderflow
        ))
    ));

    // Normal gain leaves merchant_spent unchanged and checks AVAILABLE_CAP against total_spent.
    let gained = snap.replacement(Edit::Gain(5)).unwrap();
    assert_eq!(gained.merchant_spent, 25);
    assert_eq!(gained.count_a, 85);
    assert_eq!(gained.quantity, Some(24));

    // At AVAILABLE_CAP boundary with merchant_spent = 25, paid = 30:
    let near_cap = nioh3_save::shura_jade::Snapshot {
        count_a: i32::MAX as u32 + 55,
        ..snap
    };
    assert!(matches!(
        near_cap.replacement(Edit::Gain(1)),
        Err(SaveReadError::ShuraJadeGain(
            nioh3_domain::shura_jade::GainError::Overflow
        ))
    ));
}

#[test]
fn shura_jade_ignores_stray_merchant_spent_tag_on_pc30001_and_requires_adjacent_on_pc30101() {
    use nioh3_save::shura_jade::snapshot;

    // 0x0300_0001 save with malformed stray 0x23f0_34b1 bytes in an unrelated body region.
    let mut malformed = jade_fixture(3, 0x12_be75);
    put(&mut malformed, 0x50_0000, 0x23f0_34b1);
    put(&mut malformed, 0x50_0004, 0xdead_beef);
    patch_user_checksum(&mut malformed).unwrap();
    let snap = snapshot(&malformed).unwrap();
    assert_eq!(snap.merchant_spent, 0);
    assert_eq!(snap.count_a, 80);

    // 0x0300_0001 save with a valid-looking 0x23f0_34b1 TLV (width=4, value=99) AND a duplicate
    // stray 0x23f0_34b1 in unrelated payload regions must still ignore it and report 0.
    let mut framed = jade_fixture(3, 0x12_be75);
    put(&mut framed, 0x50_0000, 0x23f0_34b1);
    put(&mut framed, 0x50_0004, 4);
    put(&mut framed, 0x50_0008, 99);
    put(&mut framed, 0x50_1000, 0x23f0_34b1);
    patch_user_checksum(&mut framed).unwrap();
    let snap = snapshot(&framed).unwrap();
    assert_eq!(snap.merchant_spent, 0);
    assert_eq!(snap.count_a, 80);

    // 0x0301_0001 save missing 0x23f0_34b1 at count_b + 4 must still fail closed,
    // even if a stray 0x23f0_34b1 TLV exists elsewhere in the body.
    let mut missing = framed.clone();
    put(&mut missing, 8, PC30101_REVISION);
    put(&mut missing, 0x15c, PC30101_REVISION);
    patch_user_checksum(&mut missing).unwrap();
    assert!(snapshot(&missing).is_err());

    // 0x0301_0001 save with 0x23f0_34b1 at count_b + 4 succeeds even if stray 0x23f0_34b1
    // bytes also occur elsewhere in the save body.
    let counter = 0x43_a689;
    put(&mut missing, counter + 33, 0x23f0_34b1);
    put(&mut missing, counter + 37, 4);
    put(&mut missing, counter + 41, 25);
    patch_user_checksum(&mut missing).unwrap();
    let snap = snapshot(&missing).unwrap();
    assert_eq!(snap.merchant_spent, 25);
}

#[test]
#[ignore = "requires a local decrypted PC 3.1.1.0 save via NIOH3_PC3110_PLAINTEXT"]
fn real_pc3110_plaintext_save_parses_all_subsystems_read_only() {
    let path = std::env::var("NIOH3_PC3110_PLAINTEXT")
        .expect("set NIOH3_PC3110_PLAINTEXT to a local decrypted 0x0301_0001 save");
    let plain = std::fs::read(&path).expect("read decrypted save");
    let revision = u32::from_le_bytes(plain[8..12].try_into().unwrap());
    assert_eq!(revision, PC30101_REVISION);
    assert_eq!(UserLayout::detect(&plain).unwrap(), UserLayout::Pc30001);

    let jade = nioh3_save::shura_jade::snapshot(&plain).expect("shura_jade::snapshot");
    let available = jade
        .paid
        .and_then(|p| p.checked_add(u64::from(jade.merchant_spent)))
        .and_then(|spent| u64::from(jade.count_a).checked_sub(spent));

    let loadout =
        nioh3_save::loadout::inspect(&plain, nioh3_domain::loadout::SourceSelection::Active)
            .expect("loadout::inspect");
    let occupied_presets = loadout.headers.iter().filter(|p| p.occupied).count();

    let catalog_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../nioh3-protected/data/skill_capacity_catalog_v302.json");
    let catalog = std::fs::read_to_string(&catalog_path).expect("read skill capacity catalog");
    let decrypted = DecryptedSave::from_container(
        &nioh3_save::encrypt_container(&plain).expect("encrypt container"),
    )
    .expect("decrypt container");
    let skill_cap =
        nioh3_save::skill_capacity::analyze(&decrypted, &catalog).expect("skill_capacity::analyze");
    let summary_len = skill_cap["summary"].as_array().map_or(0, Vec::len);

    println!(
        "PC3110_PARSE_OK revision=0x{revision:08x} layout=Pc30001 \
         jade.count_a={} jade.paid={:?} jade.merchant_spent={} jade.available={:?} \
         jade.quantity={:?} jade.count_b={} jade.stat={:?} \
         loadout.level={} loadout.occupied_presets={} loadout.inventory_len={} \
         skill_capacity.summary_len={}",
        jade.count_a,
        jade.paid,
        jade.merchant_spent,
        available,
        jade.quantity,
        jade.count_b,
        jade.stat,
        loadout.active.level,
        occupied_presets,
        loadout.inventory.len(),
        summary_len,
    );
    assert!(available.is_some(), "expected non-underflowing jade budget");
    if let Ok(expected) = std::env::var("NIOH3_PC3110_EXPECT_MERCHANT_SPENT") {
        let expected: u32 = expected.parse().expect("valid u32 expected merchant_spent");
        assert_eq!(jade.merchant_spent, expected);
    }
    assert!(summary_len > 0);
}
