//! Diagnostic controls used only by the packaged read-only acceptance test.
//! Both inputs are owner-authorized copies, neither path is opened for writing.
//! Outputs are deliberately incomplete fixtures, never suitable for use in game.
use nioh3_domain::loadout::{Bank, SourceSelection};
use nioh3_pc30001::{equipment_rules::melee_family_index, Resources};
use nioh3_save::{equipment_record, DecryptedSave, UserLayout};
use std::{env, fs, io::Write, path::Path};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().collect();
    if args.len() != 5 {
        return Err("expected game, two isolated copies and new fixture directory".into());
    }
    let r = Resources::load(Path::new(&args[1]))?;
    let read = |n: usize| -> Result<_, Box<dyn std::error::Error>> {
        let save = DecryptedSave::from_container(&fs::read(&args[n])?)?;
        let bytes = save.as_bytes();
        nioh3_save::codec::verify_user_checksum(bytes)?;
        let view = nioh3_save::loadout::inspect(bytes, SourceSelection::Active)
            .map_err(|_| "unsupported copy")?;
        Ok((bytes.to_vec(), view))
    };
    let (donor, owner) = read(2)?;
    let (mut plain, s) = read(3)?;
    let target = Path::new(&args[4]);
    if target.exists() {
        return Err("choose a new output directory".into());
    }
    let torso = s.active.positions[4]
        .as_ref()
        .ok_or("requires an equipped torso")?;
    if torso.key() != 0 {
        return Err("requires the missing-key regression case".into());
    }
    let is_dual = |id| r.item(id).ok().and_then(melee_family_index) == Some(2);
    if s.inventory
        .iter()
        .any(|row| row.bank == Bank::Held && is_dual(row.payload.id()))
    {
        return Err("already owns dual swords".into());
    }
    let source = owner
        .inventory
        .iter()
        .find(|row| {
            row.bank == Bank::Held
                && row.worn == Some([17; 2])
                && is_dual(row.payload.id())
                && owner.owns_unique_identity(row.payload.identity().0)
                && !s.inventory.iter().any(|z| {
                    z.payload.key() == row.payload.key()
                        || z.payload.identity() == row.payload.identity()
                })
        })
        .ok_or("needs a spare non-conflicting Samurai dual sword")?;
    let layout = UserLayout::detect(&plain)?;
    let start = (0..2500)
        .find(|&i| {
            equipment_record(&plain, i).is_ok_and(nioh3_save::character::equipment_slot_is_empty)
        })
        .and_then(|i| layout.equipment(i))
        .ok_or("no fixture space")?;
    let sample = equipment_record(&donor, source.index)?;
    plain[start..start + sample.len()].copy_from_slice(sample);
    let torso_pos = layout
        .equipment(s.equipment[0][5] as usize)
        .ok_or("torso index")?;
    fs::create_dir(target)?;
    for (filename, bad) in [
        ("worn-and-dual.fixture", false),
        ("broken-mirror.fixture", true),
    ] {
        if bad {
            plain[torso_pos + 232..torso_pos + 236].copy_from_slice(&17u32.to_le_bytes());
        }
        nioh3_save::codec::patch_user_checksum(&mut plain)?;
        let sealed = nioh3_save::crypto::encrypt_container(&plain)?;
        let check = DecryptedSave::from_container(&sealed)?;
        let view = nioh3_save::loadout::inspect(check.as_bytes(), SourceSelection::Active)
            .map_err(|_| "fixture rejected")?;
        assert!(view.active.positions == s.active.positions);
        assert_eq!(view.inventory.len(), s.inventory.len() + 1);
        assert_ne!(bad, view.coverage.active_links_verified());
        fs::File::create_new(target.join(filename))?.write_all(&sealed)?;
        println!(
            "prepared {filename} with {} active slots",
            view.active.positions.iter().flatten().count()
        );
    }
    Ok(())
}
