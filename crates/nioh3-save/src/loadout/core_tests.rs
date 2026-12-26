use super::core_tables::{CorePair, Output};
use super::cores::{project_core_rebuild, ACTIVATION_FIELDS, SEEN_FIELDS};
use super::tests::{make_ref, synthetic_save_with_fb0387e4, tlv_rows, u32_at};
use super::*;
use CoreEquipBlocker as Blocker;

type Check<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
type Positions = [Option<ResolvedLocalRef>; MAX_RECORDS];
const CORES: u32 = 0xab0e9943;
const PREPARED: u32 = 0xbbfb81a6;
const NEXT: u32 = 0x7bf6f8b4;
const SEEN: u32 = 0xb4801375;
const ACTIVATION: u32 = 0x5368aec5;
const HELD: u32 = 0x938a61dd;
const SKILLS: u32 = 0x9bb231a2;
const STYLE: u32 = 0xf39d4f09;
const CLAN_BENEFITS: u32 = 0x32af52f6;
const SELECTION: u32 = 0xe6de8251;

fn put16(bytes: &mut [u8], at: usize, value: u16) {
    bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
}
fn put64(bytes: &mut [u8], at: usize, value: u64) {
    bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
}
fn read64(bytes: &[u8], at: usize) -> u64 {
    u64::from(u(bytes, at)) | (u64::from(u(bytes, at + 4)) << 32)
}

fn fixture() -> Check<Vec<u8>> {
    let mut plain = synthetic_save_with_fb0387e4()?;
    let ranges = tag_ranges(&plain)?;
    let mut end = ranges.values().map(|r| r.end).max().ok_or("no tags")?;
    let mut activation = tlv_rows(ACTIVATION, 256, ACTIVATION_FIELDS);
    let mut seen = tlv_rows(SEEN, 4096, SEEN_FIELDS);
    for row in seen[12..].as_chunks_mut::<64>().0 {
        row[63] = 0x40;
    }
    for i in 0..8 {
        let at = ranges[&HELD].start + 4 + (2 + i) * 240;
        put16(&mut plain, at, 500 + i as u16);
        put16(&mut plain, at + 6, 100);
        u32_at(&mut plain, at + 0x1c, 200 + i as u32);
        put64(&mut plain, at + 0x28, 2000 + i as u64);
        u32_at(&mut plain, at + 0xe8, 17);
        u32_at(&mut plain, at + 0xec, 17);
        put16(&mut activation, 12 + i * 84 + 8, 600 + i as u16);
        activation[12 + i * 84 + 18] = 1;
    }
    for extra in [activation, seen] {
        plain[end..end + extra.len()].copy_from_slice(&extra);
        end += extra.len();
    }
    patch_user_checksum(&mut plain)?;
    Ok(plain)
}

fn catalog(items: &[[u8; 416]]) -> VerifiedCoreTables {
    let mut digests = std::array::from_fn(|_| "0".repeat(64));
    digests[0] = digest(items);
    digests[4] = digest::<196>(&[]);
    let pairs = (0..8u16)
        .map(|i| {
            (
                500 + i,
                CorePair {
                    subtype: 600 + i,
                    yang: Output {
                        id: 700 + i,
                        active: 5,
                        inactive: 3,
                    },
                    yin: Output {
                        id: 800 + i,
                        active: 9,
                        inactive: 4,
                    },
                },
            )
        })
        .collect();
    VerifiedCoreTables {
        digests,
        pairs,
        zero_outputs: BTreeSet::from([25807, 28085]),
        magic: [0, 0, 5, 7, 10, 15, 25, 40],
        rarity_bonus: [0, 1, 2, 3, 4, 9],
    }
}

fn target(plain: &[u8], slots: &[usize]) -> Check<CorePositions> {
    let mut positions = CorePositions::default();
    for &slot in slots {
        positions[slot] = Some(make_ref(plain, LocalBank::Held, slot + 2)?);
    }
    Ok(positions)
}

fn project(plain: &[u8], positions: &CorePositions, tables: &VerifiedCoreTables) -> Check<Vec<u8>> {
    let mut out = plain.to_vec();
    project_core_rebuild(plain, &tag_ranges(plain)?, positions, tables)?.apply(&mut out);
    Ok(out)
}

fn prepare(
    plain: &[u8],
    slots: &Positions,
    items: &[[u8; 416]],
    scope: EquipScope,
) -> WriteResult<(LoadoutEquipWritePlan, EquipWritePreview)> {
    let gear = VerifiedEquipTables {
        items,
        skills: &[],
        commands: &[],
    };
    prepare_reviewed_loadout_equip(
        plain,
        slots,
        BTreeMap::new(),
        &gear,
        scope,
        Some(&catalog(items)),
        "a".repeat(64),
    )
}

#[test]
fn core_only_then_empty_clear_preserves_every_unowned_byte_and_all_retained_gaps() -> Check {
    let mut plain = fixture()?;
    let ranges = tag_ranges(&plain)?;
    let list = ranges[&PREPARED].start + 4;
    let next = ranges[&NEXT].start;
    let seen = ranges[&SEEN].start + 4;
    let slots = ranges[&CORES].start + 4;
    for row in plain[list..ranges[&PREPARED].end].as_chunks_mut::<232>().0 {
        row[0x0e] = 0xa5;
        row[0x24..0x28].fill(0xbc);
        row[0xe4..].fill(0x5c);
        for k in 0..7 {
            put16(row, 0x36 + 24 * k, 0x3f80);
        }
    }
    // The first duplicate clears bit 12 even though the later row sets it.
    put16(&mut plain, list + 232 * 10, 700);
    put16(&mut plain, list + 232 * 11, 700);
    u32_at(&mut plain, list + 232 * 11 + 24, 0x1000);
    // Sparse discovery map: row 0 is already seen, row 1 is the first hole,
    // row 2 needs a three-byte update. Preserve all its unrelated values.
    put16(&mut plain, seen + 8, 700);
    plain[seen + 18] = 1;
    put16(&mut plain, seen + 2 * 64 + 8, 701);
    plain[seen + 2 * 64 + 36] = 0x55;
    plain[seen + 2 * 64 + 63] = 0;
    plain[seen + 64 + 45] = 0xaa;
    patch_user_checksum(&mut plain)?;
    let mut positions = Positions::default();
    positions[22..].clone_from_slice(&target(&plain, &[0, 1, 2, 3, 4, 5, 6, 7])?);
    let scope = EquipScope::EquipmentScrollsAndCores;
    let (plan, preview) = prepare(&plain, &positions, &[], scope)?;
    assert_eq!(
        (
            preview.positions_written,
            preview.soul_cores_changed,
            preview.prepared_onmyo_written,
            preview.serials_consumed,
            preview.seen_items_updated
        ),
        (8, 8, 8, 8, 7)
    );
    assert!(!preview.soul_cores_untouched);
    assert_eq!(
        preview.equipment_changed + preview.scrolls_changed + preview.hell_bindings_updated,
        0
    );
    assert!(!preview.active_melee_clamped);
    let out = apply_loadout_equip(&plain, &plan)?.plaintext;
    verify_user_checksum(&out)?;
    assert_eq!(read64(&out, next), 10007);
    assert_eq!(&out[seen..seen + 64], &plain[seen..seen + 64]);
    assert_eq!(s(&out, seen + 64 + 8), 802);
    assert_eq!(
        [18, 27, 36, 45, 54, 63].map(|n| out[seen + 64 + n]),
        [1, 1, 0, 0, 0, 0x40]
    );
    assert_eq!(
        [18, 27, 36, 45, 54, 63].map(|n| out[seen + 128 + n]),
        [1, 1, 0x55, 0, 0, 0x40]
    );
    let expected = [700, 701, 802, 803, 804, 805, 806, 807];
    for (i, row) in out[list..ranges[&PREPARED].end]
        .as_chunks::<232>()
        .0
        .iter()
        .enumerate()
    {
        assert_eq!(&row[0x24..0x28], &[0xbc; 4]);
        assert_eq!(&row[0xe4..], &[0x5c; 4]);
        assert_eq!(row[14], if i < 8 { 0 } else { 0xa5 });
        for k in 0..7 {
            assert_eq!(s(row, 0x36 + 24 * k), if i < 8 { 0 } else { 0x3f80 });
            assert_eq!(u(row, 0x38 + 24 * k), u32::MAX);
        }
        if i < 8 {
            assert_eq!(u(&out, slots + 12 * i + 8), 2 + i as u32);
            assert_eq!(s(row, 0), expected[i]);
            assert_eq!(s(row, 2), expected[i]);
            assert_eq!(read64(row, 40), 9999 + i as u64);
            assert_eq!(u(row, 24), if i == 0 { 0x200000 } else { 0x201002 });
        } else {
            assert_eq!((s(row, 0), u(row, 24), read64(row, 40)), (0, 2, u64::MAX));
        }
    }
    for (at, (&before, &after)) in plain.iter().zip(&out).enumerate() {
        if before == after {
            continue;
        }
        let slot = (slots..slots + 8 * 12).contains(&at) && (at - slots) % 12 >= 8;
        let discovery = (seen..seen + 8 * 64).contains(&at)
            && matches!((at - seen) % 64, 8 | 9 | 18 | 27 | 36 | 45 | 54 | 63);
        assert!(
            slot || discovery
                || (list..list + 200 * 232).contains(&at)
                || (next..next + 8).contains(&at)
                || (USER_CHECKSUM_VALUE_OFFSET..USER_CHECKSUM_VALUE_OFFSET + 4).contains(&at),
            "offset {at:x}"
        );
    }
    assert_eq!(
        prepare(&out, &positions, &[], scope),
        Err(WriteError::NoChanges)
    );
    let (clear, preview) = prepare(&out, &Positions::default(), &[], scope)?;
    assert_eq!(
        (
            preview.positions_written,
            preview.soul_cores_changed,
            preview.prepared_onmyo_written,
            preview.serials_consumed,
            preview.seen_items_updated
        ),
        (8, 8, 0, 0, 0)
    );
    let cleared = apply_loadout_equip(&out, &clear)?.plaintext;
    assert_eq!(
        inspect(&cleared, SourceSelection::Active)
            .map_err(WriteError::from)?
            .cores,
        [EMPTY; 10]
    );
    assert!(cleared[list..ranges[&PREPARED].end]
        .as_chunks::<232>()
        .0
        .iter()
        .all(|row| s(row, 0) == 0 && u(row, 24) == 2));
    assert_eq!(&cleared[ranges[&SEEN].clone()], &out[ranges[&SEEN].clone()]);
    assert_eq!(read64(&cleared, next), 10007);
    assert_eq!(apply_loadout_equip(&cleared, &plan), Err(WriteError::Stale));
    Ok(())
}

#[test]
fn all_thirty_positions_then_unchanged_cores_and_legacy_scope() -> Check {
    let mut plain = fixture()?;
    let ranges = tag_ranges(&plain)?;
    let mut items = Vec::new();
    let mut positions = Positions::default();
    for (i, slot) in positions[..22].iter_mut().enumerate() {
        let mut item = [0u8; 416];
        let local = i % 11;
        if local == 10 {
            put16(&mut item, 338, 0xe604);
            item[0x182] = 0x12;
            *slot = Some(make_ref(&plain, LocalBank::ScrollMain, 2)?);
        } else {
            let index = 10 + i;
            let id = 1000 + i as u16;
            let at = ranges[&HELD].start + 4 + index * 240;
            put16(&mut plain, at, id);
            u32_at(&mut plain, at + 28, 3000 + i as u32);
            put64(&mut plain, at + 40, 4000 + i as u64);
            u32_at(&mut plain, at + 232, 17);
            u32_at(&mut plain, at + 236, 17);
            put16(&mut item, 338, id);
            u32_at(&mut item, 0xb0, if i < 11 { 0x800 } else { 0x1000 });
            match local {
                0 | 1 => {
                    item[0x182] = 1;
                    u32_at(&mut item, 0x58, 1);
                }
                2 => {
                    item[0x182] = 2;
                    u32_at(&mut item, 0x5c, 1);
                }
                _ => {
                    item[0x182] = 3;
                    u32_at(
                        &mut item,
                        0x60,
                        [0xdf9, 0x2b2f, 0x7b7, 0x403b, 0x9a9, 0x2d32, 0x2d32][local - 3],
                    );
                }
            }
            *slot = Some(make_ref(&plain, LocalBank::Held, index)?);
        }
        items.push(item);
    }
    positions[22..].clone_from_slice(&target(&plain, &[0, 1, 2, 3, 4, 5, 6, 7])?);
    patch_user_checksum(&mut plain)?;
    let scope = EquipScope::EquipmentScrollsAndCores;
    let (plan, preview) = prepare(&plain, &positions, &items, scope)?;
    assert_eq!(
        (
            preview.positions_written,
            preview.equipment_changed,
            preview.scrolls_changed,
            preview.soul_cores_changed
        ),
        (30, 20, 2, 8)
    );
    let mut out = apply_loadout_equip(&plain, &plan)?.plaintext;
    let view = inspect(&out, SourceSelection::Active).map_err(WriteError::from)?;
    assert_eq!(view.active.positions.iter().flatten().count(), 30);
    for (pos, entry) in positions[..22].iter_mut().enumerate() {
        if let Some(r) = entry {
            if r.bank == LocalBank::Held {
                let at = ranges[&HELD].start + 4 + r.slot_index * 240 + 232 + 4 * (pos / 11);
                assert_eq!(u(&out, at), CODES[pos % 11] as u32);
                *r = make_ref(&out, LocalBank::Held, r.slot_index)?;
            }
        }
    }
    // A passive ambiguity cannot cause a rebuild when no cores change.
    put16(&mut out, ranges[&SELECTION].start + 4 + 14, 0x9e5b);
    patch_user_checksum(&mut out)?;
    positions[10] = None;
    let (preserve, preview) = prepare(&out, &positions, &items, scope)?;
    assert!(preview.soul_cores_untouched);
    assert_eq!(
        preview.soul_cores_changed + preview.serials_consumed + preview.seen_items_updated,
        0
    );
    let preserved = apply_loadout_equip(&out, &preserve)?.plaintext;
    positions[22..].fill(None);
    let (legacy, preview) = prepare(&out, &positions, &items, EquipScope::EquipmentAndScrolls)?;
    assert!(preview.soul_cores_untouched);
    assert_ne!(preserve, legacy);
    assert_eq!(apply_loadout_equip(&out, &legacy)?.plaintext, preserved);
    for tag in [CORES, PREPARED, NEXT, SEEN, ACTIVATION, HELD] {
        assert_eq!(&out[ranges[&tag].clone()], &preserved[ranges[&tag].clone()]);
    }
    Ok(())
}

#[test]
fn passive_sources_and_inactive_polarities_are_independent() -> Check {
    let mut plain = fixture()?;
    let ranges = tag_ranges(&plain)?;
    let skill = ranges[&SKILLS].start + 4;
    let clan = ranges[&CLAN_BENEFITS].start + 4;
    let selection = ranges[&SELECTION].start + 4;
    let activation = ranges[&ACTIVATION].start + 4;
    let first = ranges[&PREPARED].start + 4;
    let positions = target(&plain, &[0, 2])?;
    let tables = catalog(&[]);
    put16(&mut plain, skill + 8, 0xee7f);
    for (learned, enabled, rank, qty) in [
        (1, 0, 1, 5),
        (0, 1, 1, 5),
        (1, 1, 0, 5),
        (1, 2, 1, 10),
        (1, 1, 2, 10),
    ] {
        plain[skill + 18] = learned;
        put16(&mut plain, skill + 36, rank);
        put16(&mut plain, skill + 46, enabled);
        let out = project(&plain, &positions, &tables)?;
        assert_eq!((s(&out, first), u(&out, first + 4)), (700, qty));
        assert_eq!((s(&out, first + 232), u(&out, first + 236)), (802, 9));
    }
    put16(&mut plain, skill + 46, 0);
    put16(&mut plain, clan + 2 * 46 + 8, 0x6744);
    put16(&mut plain, clan + 3 * 46 + 8, 0x4259);
    let unchanged = project(&plain, &positions, &tables)?;
    assert_eq!(
        (u(&unchanged, first + 4), s(&unchanged, first + 232)),
        (5, 802)
    );
    u32_at(&mut plain, ranges[&STYLE].start, 1);
    let converted = project(&plain, &positions, &tables)?;
    assert_eq!(
        (
            u(&converted, first + 4),
            s(&converted, first + 232),
            u(&converted, first + 236)
        ),
        (10, 702, 3)
    );
    plain[activation + 18] = 0;
    put16(&mut plain, activation + 2 * 84 + 8, 0);
    let inactive = project(&plain, &positions, &tables)?;
    assert_eq!(s(&inactive, first), 0);
    assert_eq!(read64(&inactive, ranges[&NEXT].start), 9999);
    u32_at(&mut plain, ranges[&STYLE].start, 0);
    let reduced = project(&plain, &positions, &tables)?;
    assert_eq!(
        (
            s(&reduced, first),
            u(&reduced, first + 4),
            s(&reduced, first + 232)
        ),
        (802, 4, 0)
    );
    put16(&mut plain, selection + 20 * 20 + 14, 0x9e5b);
    assert!(project_core_rebuild(&plain, &ranges, &positions, &tables).is_ok());
    put16(&mut plain, selection + 19 * 20 + 14, 0x9e5b);
    assert_eq!(
        project_core_rebuild(&plain, &ranges, &positions, &tables).err(),
        Some(Blocker::UnknownPassiveState)
    );
    Ok(())
}

#[test]
fn physical_magic_thresholds_on_both_revisions_and_reordered_input() -> Check {
    let mut plain = fixture()?;
    let tables = catalog(&[]);
    for revision in [0x0300_0001, 0x0301_0001] {
        for at in [8, 0x15c] {
            u32_at(&mut plain, at, revision);
        }
        let ranges = tag_ranges(&plain)?;
        // Swap contiguous attribute and guardian TLVs without
        // changing any inventory offsets. Magic must follow the tag.
        let attrs = &ranges[&0x607e11ff];
        let guardians = &ranges[&0x3520992b];
        if revision == 0x0301_0001 {
            plain[attrs.start - 8..guardians.end].rotate_left(attrs.len() + 8);
        }
        let ranges = tag_ranges(&plain)?;
        let magic = ranges[&0x607e11ff].start + 0x1c;
        for (slot, threshold) in [0, 0, 5, 7, 10, 15, 25, 40].into_iter().enumerate() {
            let positions = target(&plain, &[slot])?;
            u32_at(&mut plain, magic, threshold);
            assert_eq!(
                project_core_rebuild(&plain, &ranges, &positions, &tables)?.emitted,
                1
            );
            u32_at(&mut plain, magic, threshold.wrapping_sub(1));
            assert_eq!(
                project_core_rebuild(&plain, &ranges, &positions, &tables).err(),
                Some(Blocker::InsufficientMagic)
            );
        }
        patch_user_checksum(&mut plain)?;
        verify_user_checksum(&plain)?;
    }
    u32_at(&mut plain, 8, 0x0300_0001);
    assert_eq!(
        validate_core_equip(&plain, &Default::default(), &tables),
        Err(Blocker::UnsupportedRevision)
    );
    Ok(())
}

#[test]
fn contested_output_compares_all_five_caps_with_earlier_ties_and_inactive_rivals() -> Check {
    let mut plain = fixture()?;
    let ranges = tag_ranges(&plain)?;
    let first = ranges[&PREPARED].start + 4;
    let mut tables = catalog(&[]);
    tables.pairs.get_mut(&503).ok_or("pair")?.yin = Output {
        id: 802,
        active: 7,
        inactive: 2,
    };
    let mut positions = target(&plain, &[2, 3])?;
    let other = ranges[&HELD].start + 4 + 5 * 240;
    let tie = project(&plain, &positions, &tables)?;
    assert_eq!(
        (
            u(&tie, first + 4),
            s(&tie, first + 232),
            read64(&tie, ranges[&NEXT].start)
        ),
        (9, 0, 10000)
    );
    plain[other + 0x30] = 5;
    positions[3] = Some(make_ref(&plain, LocalBank::Held, 5)?);
    assert_eq!(u(&project(&plain, &positions, &tables)?, first + 4), 7);
    // Score 100 vs 50 at cap 5 and 100 vs 150 at cap 15.
    plain[other + 0x30] = 0;
    u32_at(&mut plain, other + 0x18, 0x0020_0000);
    put16(&mut plain, other + 10, 120);
    positions[3] = Some(make_ref(&plain, LocalBank::Held, 5)?);
    assert_eq!(
        project_core_rebuild(&plain, &ranges, &positions, &tables).err(),
        Some(Blocker::ContestedCap)
    );
    // Same projected ID in Yang and converted Yin. A stronger inactive rival
    // must still win the comparison and then be skipped at construction.
    let mut duplicates = target(&plain, &[0, 2])?;
    tables.pairs.get_mut(&502).ok_or("pair")?.yang.id = 700;
    put16(&mut plain, ranges[&CLAN_BENEFITS].start + 4 + 8, 0x6744);
    plain[ranges[&ACTIVATION].start + 4 + 2 * 84 + 18] = 0;
    plain[other - 240 + 0x30] = 5;
    duplicates[2] = Some(make_ref(&plain, LocalBank::Held, 4)?);
    assert_eq!(
        project_core_rebuild(&plain, &ranges, &duplicates, &tables)?.emitted,
        0
    );
    Ok(())
}

#[test]
fn core_refusals_cover_maps_ownership_purification_zero_pairs_and_shared_serials() -> Check {
    let mut plain = fixture()?;
    let ranges = tag_ranges(&plain)?;
    let held = ranges[&HELD].start + 4 + 2 * 240;
    let seen = ranges[&SEEN].start + 4;
    let activation = ranges[&ACTIVATION].start + 4;
    let next = ranges[&NEXT].start;
    let tables = catalog(&[]);
    let positions = target(&plain, &[0])?;
    let reason = |bytes: &[u8], refs: &CorePositions| {
        project_core_rebuild(bytes, &ranges, refs, &tables).err()
    };
    let mut dup = positions.clone();
    dup[1] = positions[0].clone();
    assert_eq!(reason(&plain, &dup), Some(Blocker::DuplicateIdentity));
    dup[1] = Some(make_ref(&plain, LocalBank::Storage, 5)?);
    assert_eq!(
        reason(&plain, &dup),
        Some(Blocker::Equipment(EquipBlocker::ItemsInStorage))
    );
    put64(&mut plain, held + 240 + 40, 2000);
    assert_eq!(reason(&plain, &positions), Some(Blocker::DuplicateIdentity));
    put64(&mut plain, held + 240 + 40, 2001);
    u32_at(&mut plain, held + 24, UNPURIFIED_FLAG);
    assert_eq!(
        reason(&plain, &target(&plain, &[0])?),
        Some(Blocker::UnpurifiedCore)
    );
    u32_at(&mut plain, held + 24, 0);
    for id in [25807, 28085] {
        put16(&mut plain, held, id);
        assert_eq!(
            reason(&plain, &target(&plain, &[0])?),
            Some(Blocker::ZeroOutput)
        );
    }
    put16(&mut plain, held, 500);
    for (counter, expected) in [
        (0, Blocker::SerialConflict),
        (1003, Blocker::SerialConflict),
        (2000, Blocker::SerialConflict),
        (u64::MAX - 1, Blocker::SerialOverflow),
        (u64::MAX, Blocker::SerialOverflow),
    ] {
        put64(&mut plain, next, counter);
        assert_eq!(reason(&plain, &positions), Some(expected));
    }
    put64(&mut plain, next, u64::from(u32::MAX));
    let out = project(&plain, &positions, &tables)?;
    assert_eq!(read64(&out, next), 1 << 32);
    for at in [
        activation,
        seen + 10,
        ranges[&CORES].start + 4,
        ranges[&PREPARED].start,
    ] {
        plain[at] ^= 1;
        assert_eq!(reason(&plain, &positions), Some(Blocker::MalformedLayout));
        plain[at] ^= 1;
    }
    put16(&mut plain, activation + 84 + 8, 600);
    assert_eq!(reason(&plain, &positions), Some(Blocker::MalformedLayout));
    put16(&mut plain, activation + 84 + 8, 601);
    for i in 0..4096 {
        put16(&mut plain, seen + 64 * i + 8, 10000 + i as u16);
    }
    assert_eq!(reason(&plain, &positions), Some(Blocker::SeenCapacityFull));
    put16(&mut plain, seen + 8, 700);
    plain[seen + 18] = 1;
    let seen_before = project(&plain, &positions, &tables)?;
    assert_eq!(
        &seen_before[ranges[&SEEN].clone()],
        &plain[ranges[&SEEN].clone()]
    );
    assert_eq!(u(&seen_before, ranges[&PREPARED].start + 4 + 24), 0x201000);
    put16(&mut plain, seen + 64 + 8, 700);
    assert_eq!(reason(&plain, &positions), Some(Blocker::MalformedLayout));
    Ok(())
}

#[test]
fn core_transaction_freezes_scope_and_replays_only_the_reviewed_bytes() -> Check {
    let plain = fixture()?;
    let mut positions = Positions::default();
    positions[22..].clone_from_slice(&target(&plain, &[0, 3, 7])?);
    let (frozen, preview) = prepare(
        &plain,
        &positions,
        &[],
        EquipScope::EquipmentScrollsAndCores,
    )?;
    let mut wrong_scope = frozen.clone();
    wrong_scope
        .authorization
        .as_mut()
        .ok_or("missing binding")?
        .scope = EquipScope::EquipmentAndScrolls;
    assert_eq!(
        apply_loadout_equip(&plain, &wrong_scope),
        Err(WriteError::Stale)
    );
    let mut wrong_revision = frozen.clone();
    wrong_revision
        .authorization
        .as_mut()
        .ok_or("missing binding")?
        .revision ^= 0x10000;
    assert_eq!(
        apply_loadout_equip(&plain, &wrong_revision),
        Err(WriteError::Stale)
    );
    let expected = apply_loadout_equip(&plain, &frozen)?;
    assert_eq!(expected.preview, preview);

    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let root = std::env::temp_dir().join(format!("nioh3-core-equip-tx-{unique}"));
    std::fs::create_dir(&root)?;
    let save = root.join("123456/SAVEDATA00/SAVEDATA.BIN");
    std::fs::create_dir_all(save.parent().ok_or("parent")?)?;
    let original = crate::crypto::encrypt_container(&plain)?;
    std::fs::write(&save, &original)?;
    let host = crate::SaveTransactionHost::with_faults(
        &root.join("state"),
        crate::transaction::TransactionFaults::default(),
    );
    let plan = host.plan_loadout_equip(&save, &crate::sha256_hex(&original), frozen)?;
    assert_eq!(plan.kind, crate::PlanKind::Edit);
    assert!(!host.backup_root().exists());
    assert!(host.store_plan(&plan).is_err());
    assert!(serde_json::from_slice::<crate::SavePlan>(&serde_json::to_vec(&plan)?).is_err());
    let receipt = host.commit(&plan)?;
    assert_eq!(
        receipt.outcome,
        crate::transaction::ReceiptOutcome::Committed
    );
    assert!(host.commit(&plan).is_err());
    let checkpoint = host.backup_dir(receipt.backup_id.as_deref().ok_or("missing checkpoint")?);
    let actual = crate::DecryptedSave::from_container(&std::fs::read(&save)?)?;
    assert_eq!(
        crate::sha256_hex(actual.as_bytes()),
        expected.plaintext_sha256
    );
    assert_eq!(std::fs::read(checkpoint.join("SAVEDATA.BIN"))?, original);
    std::fs::remove_dir_all(&root)?;
    Ok(())
}

/// Optional offline evidence only. Stage the six decompressed archive members
/// (including their eight-byte headers) and the three named plaintext copies
/// in the private directory below. No installation or live save path is used.
#[test]
fn loadout_historical_core_replay_when_staged() -> Check {
    let root = std::path::Path::new(r"D:\Nioh3_v080_deliverables\temp\v0828-w1a");
    let samples = [
        (
            "set1_SAVEDATA.dec",
            "2d2217d6a302389e9629b66f8e5cc2d21ffee2cbe24c066056b08e71788572a4",
        ),
        (
            "set2_SAVEDATA.dec",
            "29a737d393e789205242bbcf62ccbc8e7bb1a533d01ec945b960f8df98ce25be",
        ),
        // Plaintext of the isolated SAVEDATA-v0826-pre-accept.BIN backup.
        (
            "scope2-backup.dec",
            "af709f2ccec677e774b2add303e0ec8c316cb807e11f0e9202b0a0ff0bc03333",
        ),
    ];
    if !root.is_dir() || !samples.iter().any(|(name, _)| root.join(name).is_file()) {
        eprintln!("Skipped optional historical core replay: private copies absent");
        return Ok(());
    }
    fn rows<const N: usize>(root: &std::path::Path, ordinal: u32) -> Check<Vec<[u8; N]>> {
        let blob = std::fs::read(root.join(format!("ord{ordinal}.bin")))?;
        assert_eq!(&blob[..4], &[0, 34, 4, 32]);
        assert_eq!(blob.len(), 8 + u(&blob, 4) as usize * N);
        Ok(blob[8..].as_chunks::<N>().0.to_vec())
    }
    let items = rows(root, 282)?;
    let skills = rows(root, 351)?;
    let mut ranks = rows(root, 1094)?;
    let subtypes = rows(root, 216)?;
    let params = rows(root, 228)?;
    let rarity = rows(root, 66)?;
    let tables = VerifiedCoreTables::from_installed_rows(
        &items, &subtypes, &params, &rarity, &skills, &ranks,
    )?;
    assert_eq!(tables.pairs.len(), 95);
    assert_eq!(tables.pair(25807), Err(Blocker::ZeroOutput));
    assert_eq!(tables.pair(28085), Err(Blocker::ZeroOutput));
    ranks[974][0x40] ^= 1;
    assert!(VerifiedCoreTables::from_installed_rows(
        &items, &subtypes, &params, &rarity, &skills, &ranks
    )
    .is_err());
    let mut compared = 0;
    for (name, hash) in samples {
        let plain = std::fs::read(root.join(name))?;
        assert_eq!(crate::sha256_hex(&plain), hash);
        verify_user_checksum(&plain)?;
        let ranges = tag_ranges(&plain)?;
        let slots = ranges[&CORES].start + 4;
        let list = ranges[&PREPARED].start + 4;
        let next = ranges[&NEXT].start;
        let mut positions = CorePositions::default();
        for (i, r) in positions.iter_mut().enumerate() {
            *r = Some(make_ref(
                &plain,
                LocalBank::Held,
                u(&plain, slots + 12 * i + 8) as usize,
            )?);
        }
        assert!(!validate_core_equip(&plain, &positions, &tables)?);
        let fresh = project(&plain, &positions, &tables)?;
        assert_eq!(read64(&fresh, next), read64(&plain, next) + 8);
        assert_eq!(read64(&fresh, list + 40), read64(&plain, next));
        assert_eq!(&fresh[ranges[&SEEN].clone()], &plain[ranges[&SEEN].clone()]);
        // The historical source is a postimage. Rewind the counter to one
        // anchor and retire the eight old serials in this copy only. Their
        // identities would otherwise collide with the shared allocator.
        let mut prior = plain.clone();
        put64(&mut prior, next, read64(&plain, list + 40));
        for i in 0..8 {
            put64(&mut prior, list + 232 * i + 40, u64::MAX);
        }
        patch_user_checksum(&mut prior)?;
        let replay = project(&prior, &positions, &tables)?;
        for (i, (a, b)) in plain[list..list + 46400]
            .as_chunks::<232>()
            .0
            .iter()
            .zip(replay[list..list + 46400].as_chunks::<232>().0)
            .enumerate()
        {
            assert_eq!(a, b, "{name} row {i}");
            compared += 1;
        }
        assert_eq!(
            &replay[ranges[&SEEN].clone()],
            &plain[ranges[&SEEN].clone()]
        );
        assert_eq!(crate::sha256_hex(&std::fs::read(root.join(name))?), hash);
    }
    assert_eq!(compared, 600);
    eprintln!("Historical Prepared Onmyo: 600 rows, 139200 bytes, zero differences");
    Ok(())
}
