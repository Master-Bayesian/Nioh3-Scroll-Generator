//! Disposable, single-variable controls for the optimizer projection.
//! The fixture path must not exist. Only new test artifacts are opened for writing.
use nioh3_domain::loadout::{Bank, SourceSelection, CODES};
use nioh3_pc30001::Resources;
use nioh3_save::{DecryptedSave, UserLayout};
use std::{env, fs, io::Write, path::Path};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().collect();
    if args.len() != 4 {
        return Err("expected game, isolated input and new output folder".into());
    }
    let r = Resources::load(Path::new(&args[1]))?;
    let input = DecryptedSave::from_container(&fs::read(&args[2])?)?;
    let original = input.as_bytes();
    nioh3_save::codec::verify_user_checksum(original)?;
    let view =
        nioh3_save::loadout::inspect(original, SourceSelection::Active).map_err(|_| "read")?;
    let layout = UserLayout::detect(original)?;
    let dst = Path::new(&args[3]);
    let mut loc = Vec::new();
    for (pos, p) in view.active.positions.iter().enumerate() {
        let Some(p) = p else { continue };
        let idx = if pos >= 22 {
            view.cores[pos - 22]
        } else {
            view.equipment[pos / 11][CODES[pos % 11] as usize]
        };
        let start = if matches!(pos, 10 | 21) {
            layout.scroll(idx as usize)
        } else {
            layout.equipment(idx as usize)
        }
        .ok_or("position")?;
        if original[start..start + 232] != p.0 {
            return Err("unexpected layout".into());
        }
        loc.push((pos, start));
    }
    let loose = view
        .inventory
        .iter()
        .find(|row| {
            row.bank == Bank::Held
                && row.worn == Some([17; 2])
                && !view
                    .active
                    .positions
                    .iter()
                    .flatten()
                    .any(|p| p == &row.payload)
                && (0..10).any(|pos| r.item_fits_slot_and_style(row.payload.id(), pos))
        })
        .ok_or("loose item")?;
    loc.push((30, layout.equipment(loose.index).ok_or("missing row")?));
    let known = r
        .effect
        .rows()
        .iter()
        .find(|e| u16::from_le_bytes([e[2], e[3]]) == 0xaf2c)
        .ok_or("missing control group")?;
    let valid = u32::from(u16::from_le_bytes([known[0], known[1]]));
    let missing = (1u16..=65535)
        .find(|id| r.effect(*id).is_err())
        .ok_or("unknown id")?;
    fs::create_dir(dst)?;
    let build = |name: &str, changes: &[(usize, usize, u32, i32)]| -> Result<()> {
        let mut b = original.to_vec();
        for &(slot, j, id, x) in changes {
            let offset = loc
                .iter()
                .find(|z| z.0 == slot)
                .ok_or("empty controlled position")?
                .1
                + 0x34
                + 24 * j;
            b[offset..offset + 2].copy_from_slice(&0xaf2cu16.to_le_bytes());
            b[offset + 4..offset + 8].copy_from_slice(&id.to_le_bytes());
            b[offset + 8..offset + 12].copy_from_slice(&x.to_le_bytes());
            if (24..30).contains(&slot) {
                b[offset + 14] |= 0x20;
            }
        }
        nioh3_save::codec::patch_user_checksum(&mut b)?;
        let sealed = nioh3_save::crypto::encrypt_container(&b)?;
        let copy = DecryptedSave::from_container(&sealed)?;
        nioh3_save::codec::verify_user_checksum(copy.as_bytes())?;
        let check = nioh3_save::loadout::inspect(copy.as_bytes(), SourceSelection::Active)
            .map_err(|_| "cannot re-read")?;
        if check.inventory.len() != view.inventory.len()
            || check.active.positions.iter().flatten().count()
                != view.active.positions.iter().flatten().count()
            || check.equipment != view.equipment
            || check.cores != view.cores
            || !check.coverage.active_links_verified()
        {
            return Err("changed bindings".into());
        }
        fs::File::create_new(dst.join(format!("{name}.fixture")))?.write_all(&sealed)?;
        println!(
            "{name} changes={} occupied={}",
            changes.len(),
            check.active.positions.iter().flatten().count()
        );
        Ok(())
    };
    let wide = 0x10000 | valid;
    for (name, slot) in [
        ("weapon", 0),
        ("armor", 14),
        ("scroll", 10),
        ("yang", 22),
        ("yin", 24),
        ("candidate", 30),
    ] {
        build(name, &[(slot, 0, wide, 7777)])?;
    }
    let many = [
        (0, 6, 0xffff0000, 7),
        (8, 0, wide, 4567),
        (10, 0, 0x80000000 | valid, 7777),
        (14, 6, 0xffff0000 | valid, 99),
        (21, 1, 0x10000, 3),
        (22, 6, u32::from(missing), 2),
        (24, 6, wide, 908),
        (30, 6, 0x80000000 | valid, 9),
        (8, 1, valid, -1),
        (14, 5, valid, 1_000_001),
    ];
    let blank = many.map(|(slot, j, _, v)| (slot, j, u32::MAX, v));
    build("mixed", &many)?;
    build("blank", &blank)?;
    build("one-empty", &[(0, 0, u32::MAX, 7777)])?;
    build("known", &[(0, 0, valid, 7777)])?;
    Ok(())
}
