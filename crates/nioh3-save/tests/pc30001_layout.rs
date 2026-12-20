//! PC 3.00.01 uses the same total length as legacy saves. The header, both
//! version words, framed arrays and native checksum carry distinct evidence.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use nioh3_save::character::{self, ItemContainer, ItemQuantityBounds, ITEM_RECORD_BYTES};
use nioh3_save::layout::{SCROLL_RECORD_BYTES, SCROLL_SLOT_COUNT};
use nioh3_save::user_layout::PC30001_REVISION;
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
