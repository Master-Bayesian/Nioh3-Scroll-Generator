//! PC 3.1.1.0, synthetic tagged inventories only.
use super::tests::{make_ref, synthetic_save_with_fb0387e4, u32_at};
use super::*;
use crate::character::{apply_character_edits, equipment_record, CharacterEdit};
use crate::transaction::{PlanCommand, PlanKind, ReceiptOutcome, TransactionFaults};
use crate::{DecryptedSave, SaveTransactionHost};

type Check<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn fixture() -> Check<Vec<u8>> {
    let mut plain = synthetic_save_with_fb0387e4()?;
    for offset in [8, 0x15c] {
        u32_at(&mut plain, offset, 0x0301_0001);
    }
    let scroll = UserLayout::Pc30001.scroll(2).ok_or("scroll")?;
    u32_at(&mut plain, scroll + 20, 123);
    patch_user_checksum(&mut plain)?;
    Ok(plain)
}

fn register(plain: &[u8]) -> Check<(std::path::PathBuf, SaveTransactionHost)> {
    let root = std::env::temp_dir().join(format!(
        "studio-integrity-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    let file = root.join("123456/SAVEDATA00/SAVEDATA.BIN");
    std::fs::create_dir_all(file.parent().ok_or("save root")?)?;
    std::fs::write(&file, crate::crypto::encrypt_container(plain)?)?;
    Ok((
        file,
        SaveTransactionHost::with_faults(&root.join("state"), TransactionFaults::default()),
    ))
}

fn clean_fixture(file: &std::path::Path) -> Check<()> {
    let dir = file
        .ancestors()
        .nth(3)
        .ok_or("fixture root")?
        .canonicalize()?;
    if dir.parent() != Some(std::env::temp_dir().canonicalize()?.as_path())
        || !dir
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.starts_with(&format!("studio-integrity-{}-", std::process::id())))
    {
        return Err("unexpected fixture path".into());
    }
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

fn remove(plain: &[u8], slot: usize) -> Check<CharacterEdit> {
    Ok(CharacterEdit::RemoveEquipment {
        slot_index: slot,
        expected_original: equipment_record(plain, slot)?.to_vec(),
    })
}

fn restore(
    host: &SaveTransactionHost,
    file: &std::path::Path,
    backup_id: String,
    expected: &[u8],
) -> Check<()> {
    let plan = host.plan(
        PlanKind::Restore,
        file,
        &crate::sha256_hex(&std::fs::read(file)?),
        PlanCommand::RestoreFromBackup { backup_id },
    )?;
    assert_eq!(host.commit(&plan)?.outcome, ReceiptOutcome::Committed);
    let actual = std::fs::read(file)?;
    assert!(actual == expected);
    assert!(
        DecryptedSave::from_container(&actual)?.as_bytes()
            == DecryptedSave::from_container(expected)?.as_bytes()
    );
    Ok(())
}

#[test]
fn deleting_shared_active_records_clears_only_the_reviewed_bank_and_restores_exactly() -> Check<()>
{
    for kind in ["weapon", "scroll", "unworn"] {
        let mut plain = fixture()?;
        let offsets = UserLayout::Pc30001;
        // An equipment row and a scroll can have the same physical slot number.
        let held = offsets.equipment(0).ok_or("held")?;
        let h2 = offsets.equipment(2).ok_or("held 2")?;
        plain.copy_within(held..held + 240, h2);
        u32_at(&mut plain, h2 + 0x1c, 26);
        u32_at(&mut plain, h2 + 0x28, 2010);
        patch_user_checksum(&mut plain)?;
        let (file, host) = register(&plain)?;
        let mut pos: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT] = Default::default();
        for i in [0, 11] {
            pos[i] = Some(make_ref(&plain, LocalBank::Held, 2)?);
            pos[i + 10] = Some(make_ref(&plain, LocalBank::ScrollMain, 2)?);
        }
        let (frozen, _) = prepare_fixture_equip(
            &plain,
            LoadoutEquipWritePlan {
                authorization: None,
                cores: CoreDirective::Preserve,
                expected_plaintext_sha256: crate::sha256_hex(&plain),
                equipment_positions: pos,
                hell_skill_bindings: BTreeMap::new(),
                expected_output_plaintext_sha256: String::new(),
            },
        )?;
        let hash = crate::sha256_hex(&std::fs::read(&file)?);
        let plan = host.plan_loadout_equip(&file, &hash, frozen)?;
        assert_eq!(host.commit(&plan)?.outcome, ReceiptOutcome::Committed);
        let original = std::fs::read(&file)?;
        let held = DecryptedSave::from_container(&original)?;
        let before = held.as_bytes();
        let source = inspect(before, SourceSelection::Active).map_err(WriteError::from)?;
        assert_eq!(source.coverage, Coverage::Complete);
        let hash = crate::sha256_hex(&original);
        let plan = match kind {
            "scroll" => host.plan_delete(&file, &hash, vec![2])?,
            _ => host.plan_character_edit(
                &file,
                &hash,
                vec![remove(before, if kind == "weapon" { 2 } else { 0 })?],
            )?,
        };
        let receipt = host.commit(&plan)?;
        assert_eq!(receipt.outcome, ReceiptOutcome::Committed);
        let decrypted = DecryptedSave::from_container(&std::fs::read(&file)?)?;
        let edited = decrypted.as_bytes();
        let reopened = inspect(edited, SourceSelection::Active).map_err(WriteError::from)?;
        assert_eq!(reopened.coverage, Coverage::Complete);
        let mut expected = source.equipment;
        for style in &mut expected {
            match kind {
                "weapon" => style[SlotCode::Melee1 as usize] = EMPTY,
                "scroll" => style[SlotCode::Scroll as usize] = EMPTY,
                _ => {}
            }
        }
        assert_eq!(reopened.equipment, expected);
        assert_eq!(reopened.cores, source.cores);
        let tags = tag_ranges(before)?;
        for tag in [0x7d6ab068, 0xbbfb81a6, 0xab0e9943, 0xfe422a50] {
            let range = tags[&tag].clone();
            assert!(before[range.clone()] == edited[range]);
        }
        restore(
            &host,
            &file,
            receipt.backup_id.ok_or("missing backup")?,
            &original,
        )?;
        clean_fixture(&file)?;
    }
    Ok(())
}

#[test]
fn removal_refuses_an_active_core_but_allows_an_unrelated_partial_inventory() -> Check<()> {
    let mut plain = fixture()?;
    let ranges = tag_ranges(&plain)?;
    let cores = group_range(&ranges, &plain, 0xab0e9943, 10, 12)?;
    u32_at(&mut plain, cores.start + 8, 1);
    let held = UserLayout::Pc30001.equipment(0).ok_or("held")?;
    // The pre-existing duplicate belongs to a different record and the storehouse.
    u32_at(&mut plain, held + 0x28, 1003);
    patch_user_checksum(&mut plain)?;
    assert_eq!(
        inspect(&plain, SourceSelection::Active)
            .map_err(WriteError::from)?
            .coverage,
        Coverage::IdentityConflicts
    );
    assert!(apply_character_edits(&plain, &[remove(&plain, 1)?]).is_err());
    let (edited, _) = apply_character_edits(&plain, &[remove(&plain, 0)?])?;
    assert_eq!(u(&edited, cores.start + 8), 1);
    assert!(equipment_record(&edited, 1)? == equipment_record(&plain, 1)?);
    Ok(())
}

#[test]
fn removal_clamps_melee_and_unbinds_only_the_last_unmastered_user() -> Check<()> {
    let mut plain = fixture()?;
    let layout = UserLayout::Pc30001;
    let h0 = layout.equipment(0).ok_or("held")?;
    let h2 = layout.equipment(2).ok_or("held 2")?;
    plain.copy_within(h0..h0 + 240, h2);
    u32_at(&mut plain, h2 + 0x1c, 25);
    u32_at(&mut plain, h2 + 0x28, 2001);
    let skill = 0x99afu16;
    for (index, at) in [h0, h2].into_iter().enumerate() {
        plain[at + 0x10..at + 0x12].copy_from_slice(&skill.to_le_bytes());
        u32_at(&mut plain, at + 0x18, HELL_WEAPON_FLAG | 0x80);
        u32_at(&mut plain, at + 0xe8, index as u32);
    }
    let ranges = tag_ranges(&plain)?;
    let active = group_range(&ranges, &plain, 0x6b52db66, 2, 80)?.start + 12;
    u32_at(&mut plain, active, 0);
    u32_at(&mut plain, active + 4, 2);
    let hell = group_range(&ranges, &plain, 0xbad30588, HELL_BINDING_COUNT, 2)?.start;
    plain[hell..hell + 2].copy_from_slice(&skill.to_le_bytes());
    patch_user_checksum(&mut plain)?;
    let (mut edited, _) = apply_character_edits(&plain, &[remove(&plain, 0)?])?;
    assert_eq!(u(&edited, ranges[&0xde252889].start), 1);
    assert_eq!(s(&edited, hell), skill);
    patch_user_checksum(&mut edited)?;
    let (last, _) = apply_character_edits(&edited, &[remove(&edited, 2)?])?;
    assert_eq!(s(&last, hell), 0);
    let (batch, _) = apply_character_edits(&plain, &[remove(&plain, 0)?, remove(&plain, 2)?])?;
    assert_eq!(s(&batch, hell), 0);
    let original = equipment_record(&plain, 2)?.to_vec();
    let mut replacement = original.clone();
    u32_at(&mut replacement, 0x18, 0x80);
    let (mixed, _) = apply_character_edits(
        &plain,
        &[
            remove(&plain, 0)?,
            CharacterEdit::Equipment {
                slot_index: 2,
                expected_original: original,
                replacement,
            },
        ],
    )?;
    assert_eq!(s(&mixed, hell), 0);
    Ok(())
}

fn addition(plain: &[u8], slot_index: usize, key: u32, serial: u32) -> Check<CharacterEdit> {
    let free = equipment_record(plain, slot_index)?.to_vec();
    let record = crate::character::build_generated_equipment_record(
        &free,
        equipment_record(plain, 0)?,
        key,
        serial,
    )?;
    Ok(CharacterEdit::AddEquipment {
        slot_index,
        expected_free: free,
        record,
        key,
        serial,
    })
}

#[test]
fn reservations_skip_all_known_banks_without_repairing_old_duplicates() -> Check<()> {
    use crate::character::{equipment_counters, equipment_reservations};
    let mut plain = fixture()?;
    let layout = UserLayout::Pc30001;
    let tags = tag_ranges(&plain)?;
    for (i, (tag, count, stride)) in identity::BANKS.into_iter().enumerate() {
        let base = group_range(&tags, &plain, tag, count * stride, 1)?.start;
        let slot = base
            + stride
                * match tag {
                    0xfe422a50 => 5,
                    0xd73a7c7f => 2,
                    _ => 0,
                };
        if s(&plain, slot) == 0 {
            plain[slot..slot + 2].copy_from_slice(&0x1144u16.to_le_bytes());
        }
        u32_at(&mut plain, slot + 40, 9999 + i as u32);
    }
    // Already present two-owner serial and a stale equipment key. Existing
    // scroll keys are governed by their own range and may be equal.
    let other = layout.equipment(1).ok_or("other")?;
    u32_at(&mut plain, other + 40, 9999);
    u32_at(&mut plain, layout.inventory_key(), 11);
    assert_eq!(
        equipment_reservations(&plain, 2)?,
        vec![(14, 10005), (15, 10006)]
    );
    assert_eq!(
        crate::codec::allocate_scroll_generation_serials(&plain, 2)?,
        vec![10005, 10006]
    );
    assert!(apply_character_edits(&plain, &[addition(&plain, 2, 11, 9999)?]).is_err());
    let (after, _) = apply_character_edits(
        &plain,
        &[
            addition(&plain, 2, 14, 10005)?,
            addition(&plain, 3, 15, 10006)?,
        ],
    )?;
    assert_eq!(equipment_counters(&after)?, (16, 10007));
    assert_eq!(identity::serial(equipment_record(&after, 1)?), 9999);
    assert_eq!(identity::serial(equipment_record(&after, 2)?), 10005);
    assert_eq!(identity::serial(equipment_record(&after, 3)?), 10006);
    // Duplicating a completely unrelated tag must not conceal Prepared.
    u32_at(&mut plain, tags[&0xf39d4f09].start - 8, 0x607e11ff);
    assert!(tag_ranges(&plain).is_err());
    assert_eq!(equipment_reservations(&plain, 1)?, vec![(14, 10005)]);
    // An invalid size on Prepared itself is ambiguous.
    u32_at(&mut plain, tags[&0xbbfb81a6].start, 1);
    assert!(equipment_reservations(&plain, 1).is_err());
    Ok(())
}

#[test]
fn bounded_low_word_writer_preserves_the_donor_and_cannot_wrap() -> Check<()> {
    use crate::character::equipment_reservations;
    let mut plain = fixture()?;
    let layout = UserLayout::Pc30001;
    let counter = layout.generation_serial();
    let other = layout.equipment(0).ok_or("other")?;
    u32_at(&mut plain, other + 40, 1005);
    u32_at(&mut plain, other + 44, 7);
    assert_eq!(
        crate::codec::allocate_serials(&plain, 2, |_| 7)?,
        vec![1006, 1007]
    );
    assert_eq!(
        crate::codec::allocate_serials(&plain, 1, |_| 0)?,
        vec![1005]
    );
    let mut forged = addition(&plain, 2, 201, 9999)?;
    if let CharacterEdit::AddEquipment { record, .. } = &mut forged {
        u32_at(record, 44, 7);
    }
    assert!(apply_character_edits(&plain, &[forged]).is_err());
    u32_at(&mut plain, counter + 4, 1);
    assert!(equipment_reservations(&plain, 1).is_err());
    u32_at(&mut plain, counter + 4, 0);
    u32_at(&mut plain, counter, u32::MAX - 1);
    assert!(equipment_reservations(&plain, 2).is_err());
    assert_eq!(
        equipment_reservations(&plain, 1)?,
        vec![(201, u32::MAX - 1)]
    );
    u32_at(&mut plain, other + 44, 0);
    u32_at(&mut plain, other + 40, u32::MAX - 1);
    assert!(equipment_reservations(&plain, 1).is_err());
    u32_at(&mut plain, counter, 0);
    assert!(equipment_reservations(&plain, 1).is_err());
    Ok(())
}

#[test]
fn dangling_old_slot_cannot_silently_equip_a_new_item_or_block_other_banks() -> Check<()> {
    let mut plain = fixture()?;
    let tags = tag_ranges(&plain)?;
    let row = active_rows(&plain, &tags)?.start + 12;
    let core = group_range(&tags, &plain, 0xab0e9943, 10, 12)?.start + 8;
    u32_at(&mut plain, row, 2);
    u32_at(&mut plain, core, 3);
    u32_at(&mut plain, row + 15 * 4, 2);
    u32_at(&mut plain, row + 80 + 15 * 4, 4);
    assert!(matches!(
        inspect(&plain, SourceSelection::Active),
        Err(Error::Reference)
    ));
    for slot in [2, 3] {
        assert!(matches!(
            apply_character_edits(&plain, &[addition(&plain, slot, 201, 9999)?]),
            Err(crate::SaveReadError::ActiveReference)
        ));
    }
    assert_eq!(
        crate::character::next_free_equipment_slot(&plain, &[]),
        Some(4)
    );
    assert_eq!(crate::transform::scroll_destinations(&plain, 1)?, vec![3]);
    assert_eq!(
        crate::transform::scroll_destinations(&plain, 2)?,
        vec![5, 6]
    );
    let mut after = plain.clone();
    let at = UserLayout::Pc30001.scroll(2).ok_or("scroll")?;
    after[at..at + 232].fill(0);
    ActiveBank::Scroll.apply(&plain, &mut after, &[2])?;
    assert_eq!(u(&after, row + 15 * 4), EMPTY);
    assert_eq!(u(&after, row + 80 + 15 * 4), 4);
    assert_eq!(u(&after, row), 2);
    assert_eq!(u(&after, core), 3);
    Ok(())
}
