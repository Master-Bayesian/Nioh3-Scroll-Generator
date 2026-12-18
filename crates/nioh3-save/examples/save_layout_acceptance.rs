//! Verify inventory reads and guarded edits on an isolated copy of a supplied
//! user container. The supplied file is never registered as a write target.
use nioh3_save::character::{self, ItemContainer, ITEM_RECORD_BYTES};
use nioh3_save::layout::RECORD_LOCK_FLAG;
use nioh3_save::transaction::ReceiptOutcome;
use nioh3_save::{
    sha256_hex, CharacterEdit, Currency, DecryptedSave, PlanCommand, PlanKind, SaveInventory,
    SaveTransactionHost, SlotEdit, EQUIPMENT_SLOT_COUNT, USER_CONTAINER_BYTES,
};
use serde_json::json;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn check(ok: bool, note: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(note.to_owned().into())
    }
}

fn toggle(bytes: &mut [u8]) {
    bytes[0x18] ^= RECORD_LOCK_FLAG as u8;
}

fn restore(host: &SaveTransactionHost, save: &Path, backup: String, original: &[u8]) -> Result<()> {
    let plan = host.plan(
        PlanKind::Restore,
        save,
        &sha256_hex(&fs::read(save)?),
        PlanCommand::RestoreFromBackup { backup_id: backup },
    )?;
    let receipt = host.commit(&plan)?;
    check(
        receipt.outcome == ReceiptOutcome::Committed && fs::read(save)? == original,
        "restore failed",
    )
}

fn only_changed(before: &[u8], after: &[u8], fields: &[(usize, usize)]) -> Result<usize> {
    let mut count = 0;
    for (i, (x, y)) in before.iter().zip(after.iter()).enumerate() {
        if x == y {
            continue;
        }
        if (0x900194..0x900198).contains(&i) {
            continue;
        }
        check(
            fields
                .iter()
                .any(|(offset, len)| (*offset..*offset + *len).contains(&i)),
            "unexpected change outside selected fields",
        )?;
        count += 1;
    }
    check(count > 0, "missing mutation")?;
    nioh3_save::codec::verify_user_checksum(after)?;
    Ok(count)
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    check(
        args.len() == 2,
        "usage: save_layout_acceptance <source container> <fresh scratch>",
    )?;
    let input = fs::canonicalize(&args[0])?;
    let target = PathBuf::from(&args[1]);
    let parent = fs::canonicalize(target.parent().ok_or("missing scratch parent")?)?;
    check(
        !target.exists() && !input.starts_with(&target) && !input.starts_with(parent.join("42")),
        "use a fresh separate scratch directory",
    )?;
    check(
        fs::metadata(&input)?.len() == USER_CONTAINER_BYTES as u64,
        "unexpected user file length",
    )?;
    let original = fs::read(&input)?;
    let initial = sha256_hex(&original);
    let save = DecryptedSave::from_container(&original)?;
    nioh3_save::codec::verify_user_checksum(save.as_bytes())?;
    let layout = save.layout();
    fs::create_dir(&target)?;
    let dir = target.join("42/SAVEDATA01");
    fs::create_dir_all(&dir)?;
    let path = dir.join("SAVEDATA.BIN");
    fs::write(&path, &original)?;
    fs::write(dir.join("BACKUP.BIN"), &original)?;
    let host = SaveTransactionHost::new(&target.join("state"));
    let inv = SaveInventory::load(&path, save, true)?;
    let b = inv.decrypted().as_bytes();
    let all = inv.scroll_entries(true);
    let scroll = all.first().ok_or("capture has no occupied scrolls")?;
    let src = *scroll.record_bytes();
    let mut replacement = src;
    toggle(&mut replacement);
    let plan = host.plan_edit(
        &path,
        &initial,
        vec![SlotEdit {
            slot_index: scroll.slot_index,
            expected_original: src,
            replacement,
        }],
    )?;
    let receipt = host.commit(&plan)?;
    check(
        receipt.outcome == ReceiptOutcome::Committed,
        "scroll edit failed",
    )?;
    let modified = DecryptedSave::from_container(&fs::read(&path)?)?;
    check(
        modified.raw_record(scroll.slot_index)? == replacement,
        "scroll readback",
    )?;
    let scroll_changes = only_changed(b, modified.as_bytes(), &[(scroll.record_offset + 0x18, 1)])?;
    check(
        host.plan_edit(
            &path,
            &initial,
            vec![SlotEdit {
                slot_index: scroll.slot_index,
                expected_original: src,
                replacement,
            }],
        )
        .is_err(),
        "stale source accepted",
    )?;
    restore(
        &host,
        &path,
        receipt.backup_id.ok_or("no scroll backup")?,
        &original,
    )?;

    let mut equipment = Vec::new();
    for i in 0..EQUIPMENT_SLOT_COUNT {
        let row = character::equipment_record(b, i)?;
        if !character::equipment_slot_is_empty(row) {
            character::equipment_fields(row)?;
            equipment.push(i)
        }
    }
    let chosen = *equipment.first().ok_or("capture has no equipment")?;
    let gear = character::equipment_record(b, chosen)?.to_vec();
    let mut patched = gear.clone();
    toggle(&mut patched);
    let gold = character::read_currency(b, Currency::Gold)?;
    let mut edits = vec![
        CharacterEdit::Currency {
            currency: Currency::Gold,
            expected: gold,
            replacement: gold ^ 1,
        },
        CharacterEdit::Equipment {
            slot_index: chosen,
            expected_original: gear,
            replacement: patched.clone(),
        },
    ];
    let mut fields = vec![
        (character::currency_offset(b, Currency::Gold)?, 8),
        (layout.equipment(chosen).ok_or("gear offset")? + 0x18, 1),
    ];
    let mut items = Vec::new();
    for c in ItemContainer::ALL {
        let region = character::item_region(b, c)?;
        let mut count = 0;
        let mut tested = false;
        for (slot, row) in region.as_chunks::<ITEM_RECORD_BYTES>().0.iter().enumerate() {
            if character::equipment_slot_is_empty(row) {
                continue;
            }
            count += 1;
            if let Some(q) = character::item_quantity(row).filter(|v| *v > 1) {
                if !tested {
                    fields.push((layout.item_start(c) + slot * ITEM_RECORD_BYTES + 4, 4));
                    // The layout probe only decrements a count from the fixture.
                    let bounds = match c {
                        ItemContainer::Held => {
                            character::ItemQuantityBounds::Held { carry_cap: Some(q) }
                        }
                        ItemContainer::Storage => character::ItemQuantityBounds::Storage,
                    };
                    edits.push(CharacterEdit::Item {
                        container: c,
                        slot_index: slot,
                        expected_original: row.to_vec(),
                        replacement: character::patch_item_quantity(row, q - 1, bounds)?,
                    });
                    tested = true;
                }
            }
        }
        items.push(json!({"kind":c.label(),"occupied":count,"quantity_tested":tested}));
    }
    let plan = host.plan_character_edit(&path, &initial, edits)?;
    let receipt = host.commit(&plan)?;
    check(
        receipt.outcome == ReceiptOutcome::Committed,
        "character edit failed",
    )?;
    let after = DecryptedSave::from_container(&fs::read(&path)?)?;
    let char_changes = only_changed(b, after.as_bytes(), &fields)?;
    for &(start, width) in &fields {
        check(
            b[start..start + width] != after.as_bytes()[start..start + width],
            "missing field change",
        )?;
    }
    check(
        character::read_currency(after.as_bytes(), Currency::Gold)? == (gold ^ 1)
            && character::equipment_record(after.as_bytes(), chosen)? == patched,
        "character readback",
    )?;
    restore(
        &host,
        &path,
        receipt.backup_id.ok_or("no character backup")?,
        &original,
    )?;
    check(
        fs::read(&input)? == original && fs::read(dir.join("BACKUP.BIN"))? == original,
        "source or companion changed",
    )?;
    let summary = character::save_summary(b);
    let progress = character::generation_progress(b);
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "layout":format!("{layout:?}"),"container_sha256":initial,"decoded_sha256":sha256_hex(b),
            "status":"passed","input_unchanged":true,"test_copy_restores":2,"checksum_verified":true,
            "summary":summary,"current_progress":progress.map(|p|p.progress(p.difficulty)),
            "skills":character::learned_skill_keys(b).map(|v|v.len()),
            "journal":character::mission_journal_keys(b).map(|v|v.len()),
            "drop_history_shape_valid":character::equipment_drop_unlocks(b).is_some(),
            "scrolls":all.len(),"unmapped_scrolls":all.iter().filter(|r|r.mapped_category.is_none()).count(),
            "equipment":equipment.len(),"containers":items,"stale_source_rejected":true,
            "scroll_changed_bytes_excluding_checksum":scroll_changes,
            "character_changed_bytes_excluding_checksum":char_changes,
            "game_load_verified":false
        }))?
    );
    Ok(())
}
