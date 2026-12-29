//! Read-only compatibility probe. Report categories and slot ordinals, never save data.
use nioh3_domain::loadout::{Bank, Role, SourceSelection, CODES, EMPTY};
use nioh3_pc30001::Resources;
use nioh3_save::{loadout::tag_ranges, DecryptedSave};
use std::{env, fs, path::Path};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().collect();
    let r = Resources::load(Path::new(&args[1]))?;
    for (index, filename) in args[2..].iter().enumerate() {
        let bytes = fs::read(filename)?;
        let save = DecryptedSave::from_container(&bytes)?;
        let plain = save.as_bytes();
        nioh3_save::codec::verify_user_checksum(plain).map_err(|_| "checksum")?;
        let s = nioh3_save::loadout::inspect(plain, SourceSelection::Active)
            .map_err(|_| "invalid inventory")?;
        let ranges = tag_ranges(plain).map_err(|_| "layout")?;
        println!("case={} supported_revision={} coverage={:?} incomplete={} style_known={} reserved_cores={} stage_bytes={:?}",index+1,u32::from_le_bytes(plain[8..12].try_into()?)==nioh3_save::user_layout::PC30101_REVISION,s.coverage,s.active.incomplete,s.current_style<=1,s.cores[8..].iter().filter(|&&x|x!=EMPTY).count(),ranges.get(&0xa6c2d359).map(|r|r.len()));
        for (i, row) in s.active.positions.iter().enumerate() {
            let Some(p) = row else { continue };
            let owners = s
                .inventory
                .iter()
                .filter(|x| x.payload.identity() == p.identity())
                .count();
            let role = Role::at(i);
            let fit = r.item_fits_slot_and_style(p.id(), i);
            let key = p.key() != 0;
            let good_id = s.owns_unique_identity(p.identity().0);
            let mirror = i >= 22
                || matches!(i, 10 | 21)
                || s.inventory.iter().any(|x| {
                    x.bank == Bank::Held
                        && &x.payload == p
                        && x.worn.map(|w| w[i / 11]) == Some(CODES[i % 11] as u32)
                });
            if !fit || !key || !good_id || !p.preset_eligible(role) || !mirror {
                println!("slot {i} fit={fit} key={key} good_id={good_id} owners={owners} mirror={mirror} eligible={} preset={}",p.eligible(role),p.preset_eligible(role));
            }
        }
        let mut bad = 0;
        let mut stale = 0;
        for row in &s.inventory {
            if let Some(w) = row.worn {
                for (j, c) in w.into_iter().enumerate() {
                    if c != 17
                        && (!CODES[..10].iter().any(|&code| code as u32 == c)
                            || s.equipment[j].get(c as usize) != Some(&(row.index as u32)))
                    {
                        stale += 1;
                    }
                }
            }
            if row.bank == Bank::Storage {
                continue;
            }
            let p = &row.payload;
            if !(0..30).any(|i| {
                (row.bank == Bank::ScrollMain) == matches!(i, 10 | 21)
                    && p.preset_eligible(Role::at(i))
                    && r.item_fits_slot_and_style(p.id(), i)
            }) {
                continue;
            }
            let rec =
                nioh3_domain::record::ScrollRecordBytes::from_slice(&p.0).map_err(|_| "record")?;
            for i in 0..7 {
                let slot = rec.slot(i).map_err(|_| "line")?;
                if !slot.is_empty()
                    && slot.raw_id > 65535
                    && (row.bank != Bank::ScrollMain || slot.prefix_id() != 0)
                {
                    bad += 1;
                }
            }
        }
        println!(
            "stale={stale} out_of_domain={bad} reserved_equipment={}",
            s.equipment
                .iter()
                .flatten()
                .enumerate()
                .filter(|(j, c)| **c != EMPTY && !CODES.iter().any(|&code| code as usize == j % 17))
                .count()
        );
    }
    Ok(())
}
