//! Local read-only audit for out-of-catalog lines. No records or player identifiers are exported.
use nioh3_domain::{
    loadout::{Bank, SourceSelection},
    record::ScrollRecordBytes,
};
use nioh3_pc30001::{equipment_rules::melee_family_index, Resources};
use nioh3_save::DecryptedSave;
use std::{env, fs, io::Write, path::Path};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().collect();
    if !(3..=4).contains(&args.len()) {
        return Err("expected executable and disposable copy".into());
    }
    let r = Resources::load(Path::new(&args[1]))?;
    let input = DecryptedSave::from_container(&fs::read(&args[2])?)?;
    nioh3_save::codec::verify_user_checksum(input.as_bytes())?;
    let view = nioh3_save::loadout::inspect(input.as_bytes(), SourceSelection::Active)
        .map_err(|_| "read")?;
    let layout = nioh3_save::UserLayout::detect(input.as_bytes())?;
    let mut blank = input.as_bytes().to_vec();
    let mut empty = 0;
    let mut counts = [0usize; 7];
    let mut admitted = [0usize; 2];
    let mut families = [0usize; 16];
    for row in &view.inventory {
        if row.bank == Bank::Storage {
            continue;
        }
        let scroll = row.bank == Bank::ScrollMain;
        counts[usize::from(scroll)] += 1;
        let id = row.payload.id();
        if !(0..30).any(|i| scroll == matches!(i, 10 | 21) && r.item_fits_slot_and_style(id, i)) {
            continue;
        }
        counts[2] += 1;
        if !(0..30).any(|i| {
            scroll == matches!(i, 10 | 21)
                && row
                    .payload
                    .preset_eligible(nioh3_domain::loadout::Role::at(i))
                && r.item_fits_slot_and_style(id, i)
        }) {
            continue;
        }
        admitted[usize::from(scroll)] += 1;
        let item = r.item(id)?;
        if let Some(fam) = melee_family_index(item) {
            families[usize::from(fam)] += 1;
        }
        let active = view
            .active
            .positions
            .iter()
            .enumerate()
            .filter_map(|(i, p)| (p.as_ref() == Some(&row.payload)).then_some(i))
            .collect::<Vec<_>>();
        let record = ScrollRecordBytes::from_slice(&row.payload.0).map_err(|_| "record")?;
        for j in 0..7 {
            let e = record.slot(j).map_err(|_| "slot")?;
            if e.is_empty() || (scroll && e.prefix_id() == 0) {
                continue;
            }
            if !scroll && e.prefix_id() == 0 && e.raw_id == 0xffff0000 && e.value == 0 {
                let p = layout.equipment(row.index).ok_or("index")?;
                if input.as_bytes()[p..p + 232] != row.payload.0 {
                    return Err("mismatch".into());
                }
                let k = p + 56 + 24 * j;
                blank[k..k + 4].copy_from_slice(&u32::MAX.to_le_bytes());
                empty += 1;
            }
            let alias = u16::try_from(e.raw_id);
            let known = alias.is_ok_and(|x| r.effect(x).is_ok());
            if !known || e.value < 0 || e.value > 1_000_000 {
                counts[if alias.is_err() {
                    3
                } else if !known {
                    4
                } else {
                    5
                }] += 1;
                if !active.is_empty() {
                    counts[6] += 1;
                    println!("positions={active:?} level={} item={} mode={} line={} prefix={:04x} effect={:08x} raw={} flags={:02x} known={known}",record.level(),id,item[0x182],j+1,e.prefix_id(),e.raw_id,e.value,e.effect_flags);
                }
            }
        }
    }
    println!("eligible {admitted:?}");
    println!(
        "level={} style={} active={} counts={counts:?} families={families:?}",
        view.active.level,
        view.current_style,
        view.active.positions.iter().flatten().count()
    );
    println!("zero group and value with ffff0000={empty}");
    if let Some(target) = args.get(3) {
        if empty == 0 {
            return Err("no test case".into());
        }
        nioh3_save::codec::patch_user_checksum(&mut blank)?;
        let sealed = nioh3_save::crypto::encrypt_container(&blank)?;
        let copy = DecryptedSave::from_container(&sealed)?;
        nioh3_save::codec::verify_user_checksum(copy.as_bytes())?;
        let after = nioh3_save::loadout::inspect(copy.as_bytes(), SourceSelection::Active)
            .map_err(|_| "fixture")?;
        if after.equipment != view.equipment
            || after.cores != view.cores
            || after.inventory.len() != view.inventory.len()
            || !after.coverage.active_links_verified()
        {
            return Err("changed links".into());
        }
        fs::File::create_new(target)?.write_all(&sealed)?;
    }
    Ok(())
}
