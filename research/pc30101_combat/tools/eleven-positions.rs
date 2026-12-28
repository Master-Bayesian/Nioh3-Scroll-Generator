//! Private, in-memory integration fixture. Sibling of the repository's existing tests.
use super::tests::{make_ref, synthetic_save_with_fb0387e4, u32_at};
use super::*;
use nioh3_pc30001::Resources;
use serde_json::json;
use std::{env, fs, path::PathBuf};

#[test]
fn verify_eleven_positions() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env::var_os("DLC2_RESEARCH").ok_or("missing work root")?);
    let exe = PathBuf::from(env::var_os("NIOH3_PC30001_EXECUTABLE").ok_or("missing version path")?);
    let r = Resources::load(&exe).map_err(|e| format!("installed rows: {e:?}"))?;
    let tables = VerifiedEquipTables::from_installed_rows(
        r.item.rows(),
        r.stone_table_130.rows(),
        r.skill_commands.rows(),
    )?;
    let mut reports = vec![];
    for name in ["eccentric", "atago"] {
        let source = fs::read(root.join(format!("eleven-{name}.bin")))?;
        assert_eq!(source.len(), 11 * 232);
        let mut plain = synthetic_save_with_fb0387e4()?;
        let revision = 0x0301_0001;
        for at in [8, 0x15c] {
            u32_at(&mut plain, at, revision);
        }
        let mut pos: [Option<ResolvedLocalRef>; EQUIP_POSITIONS_COUNT] = Default::default();
        let ranges = tag_ranges(&plain)?;
        let held = group_range(&ranges, &plain, 0x938a61dd, 2500 * 240, 1)?;
        let scrolls = group_range(&ranges, &plain, 0xd73a7c7f, 400 * 232, 1)?;
        let attrs = group_range(&ranges, &plain, 0x607e11ff, 7, 4)?;
        for (j, value) in [100, 25, 50, 200, 130, 25, 82].into_iter().enumerate() {
            u32_at(&mut plain, attrs.start + 4 * j, value);
        }
        let mut refs = Vec::new();
        for (j, chunk) in source.as_chunks::<232>().0.iter().enumerate() {
            let k = 20 + j;
            let (bank, addr) = if j == 10 {
                (LocalBank::ScrollMain, scrolls.start + k * 232)
            } else {
                (LocalBank::Held, held.start + k * 240)
            };
            plain[addr..addr + 232].copy_from_slice(chunk);
            if j != 10 {
                for at in [addr + 232, addr + 236] {
                    u32_at(&mut plain, at, EQUIPMENT_NOT_WORN);
                }
            }
            refs.push((bank, k, addr));
        }
        patch_user_checksum(&mut plain)?;
        for (j, &(bank, k, _)) in refs.iter().enumerate() {
            pos[j] = Some(make_ref(&plain, bank, k)?);
        }
        let mut cases = vec![];
        for (what, slot) in [
            ("unrevealed", 10),
            ("unpurified_armor", 3),
            ("unpurified_scroll", 10),
        ] {
            let mut temp = plain.clone();
            let mut choice = pos.clone();
            let (bank, k, addr) = refs[slot];
            let flags = u(&temp, addr + 24);
            let changed = if what == "unrevealed" {
                flags & !SCROLL_EQUIPPABLE_FLAG
            } else {
                flags | 0x400
            };
            assert_ne!(flags, changed);
            u32_at(&mut temp, addr + 24, changed);
            patch_user_checksum(&mut temp)?;
            choice[slot] = Some(make_ref(&temp, bank, k)?);
            let outcome = prepare_loadout_equip(&temp, choice, BTreeMap::new(), &tables);
            assert!(matches!(outcome, Err(WriteError::MissingItems)));
            cases.push(json!({"case":what,"expected":"MissingItems"}));
        }
        for (what, a, b) in [
            ("melee_ranged_swap", 0, 2),
            ("head_body_swap", 3, 4),
            ("accessory_weapon_swap", 9, 1),
            ("wrong_bank", 10, 9),
            ("same_held_index_twice", 0, 1),
        ] {
            let mut choice = pos.clone();
            if what == "same_held_index_twice" {
                choice[b] = choice[a].clone();
            } else {
                choice.swap(a, b);
            }
            let result = prepare_loadout_equip(&plain, choice, BTreeMap::new(), &tables);
            assert!(matches!(result, Err(WriteError::EquipIncompatible)));
            cases.push(json!({"case":what,"expected":"EquipIncompatible"}));
        }
        let before = crate::sha256_hex(&plain);
        let (plan, preview) = prepare_loadout_equip(&plain, pos, BTreeMap::new(), &tables)?;
        let output = apply_loadout_equip(&plain, &plan)?;
        verify_user_checksum(&output.plaintext)?;
        assert_eq!(preview, output.preview);
        assert_eq!(crate::sha256_hex(&plain), before);
        let result = inspect(&output.plaintext, SourceSelection::Active)
            .map_err(|e| format!("read back: {e:?}"))?;
        assert!(result.coverage == Coverage::Complete);
        for at in [8, 0x15c] {
            assert_eq!(u(&output.plaintext, at), revision);
        }
        let mut seeds = vec![];
        let mut rows = vec![];
        let mut selected = vec![];
        for (j, code) in CODES.iter().enumerate() {
            let (_, k, addr) = refs[j];
            let read = result.equipment[0][*code as usize];
            assert_eq!(read as usize, k);
            assert_eq!(result.equipment[1][*code as usize], EMPTY);
            let actual = &output.plaintext[addr..addr + 232];
            selected.extend_from_slice(actual);
            let seed = if j == 10 {
                u(actual, 0x20)
            } else {
                u32::from(s(actual, 0x22))
            };
            if j == 10 {
                assert_eq!(seed, 2965);
            } else {
                assert_ne!(seed, 0);
            }
            seeds.push(seed);
            assert_eq!(actual, &source[232 * j..232 * j + 232]);
            rows.push(json!([*code as usize, read, s(actual, 0)]));
        }
        assert_eq!(selected, source);
        let again = apply_loadout_equip(&plain, &plan)?;
        assert_eq!(again.plaintext, output.plaintext);
        reports.push(json!({"profile":name,"revision":revision,"seeds":seeds,"projection":crate::sha256_hex(&source),
            "selected_sha256":crate::sha256_hex(&selected),"source_fixture":before,
            "replay_fixture":output.plaintext_sha256,"deterministic":true,
            "worn":rows,"rejections":cases,"blank_second_style":true}));
        println!(
            "{} verified rows {}, controlled rejections {}",
            name,
            rows.len(),
            cases.len()
        );
    }
    let log = json!({"scope":"Repository fixture only. Project-generated combat records with supplied identity and reveal flag. No player save, game process, write transaction or installation.",
        "tables":[r.item.rows().len(),r.stone_table_130.rows().len(),r.skill_commands.rows().len()],
        "columns":["slot_code","fixture_index","template"],"reports":reports});
    fs::write(
        root.join("records/equip-replay.json"),
        serde_json::to_vec_pretty(&log)?,
    )?;
    Ok(())
}
