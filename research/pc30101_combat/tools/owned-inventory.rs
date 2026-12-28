// Included inside the copy of loadout/core_tests.rs in the isolated test crate.
#[test]
fn replay_owned_inventory() -> Check {
    use nioh3_pc30001::Resources;
    use serde_json::json;
    use std::{env, fs, path::PathBuf};
    let root = PathBuf::from(env::var_os("DLC2_RESEARCH").ok_or("missing work root")?);
    let exe = PathBuf::from(env::var_os("NIOH3_PC30001_EXECUTABLE").ok_or("missing version path")?);
    let r = Resources::load(&exe).map_err(|e| format!("installed rows: {e:?}"))?;
    let gear = VerifiedEquipTables::from_installed_rows(
        r.item.rows(),
        r.stone_table_130.rows(),
        r.skill_commands.rows(),
    )?;
    let rank_bytes = fs::read(root.join("stock-ranks.bin"))?;
    let (ranks, tail) = rank_bytes.as_chunks::<148>();
    assert!(tail.is_empty() && ranks.len() == 1191);
    let core = VerifiedCoreTables::from_installed_rows(
        r.item.rows(),
        r.subtype.rows(),
        r.system_params.rows(),
        r.rarity_roll.rows(),
        r.stone_table_130.rows(),
        ranks,
    )?;
    assert!(r.verified_core_tables().is_some());
    let source = fs::read(root.join("stock-items.bin"))?;
    let (bag, tail) = source.as_chunks::<232>();
    assert!(tail.is_empty() && bag.len() == 26);
    let mut serials = std::collections::BTreeSet::new();
    let mut ids = std::collections::BTreeSet::new();
    let mut blank = fixture()?;
    let revision = 0x0301_0001;
    for at in [8, 0x15c] {
        u32_at(&mut blank, at, revision);
    }
    let ranges = tag_ranges(&blank)?;
    let held = group_range(&ranges, &blank, HELD, 2500 * 240, 1)?;
    let scroll = group_range(&ranges, &blank, 0xd73a7c7f, 400 * 232, 1)?;
    let attrs = group_range(&ranges, &blank, 0x607e11ff, 7, 4)?;
    let equip = ranges[&CORES].start + 4;
    let prep = ranges[&PREPARED].start + 4;
    let mut refs = Vec::new();
    for (i, item) in bag.iter().enumerate() {
        let k = 20 + i;
        let (bank, at) = if i == 10 {
            (LocalBank::ScrollMain, scroll.start + k * 232)
        } else {
            (LocalBank::Held, held.start + k * 240)
        };
        assert!(ids.insert(u(item, 28)) && serials.insert(read64(item, 40)));
        blank[at..at + 232].copy_from_slice(item);
        if i != 10 {
            for off in [232, 236] {
                u32_at(&mut blank, at + off, EQUIPMENT_NOT_WORN);
            }
        }
        if i >= 17 {
            let act = ranges[&ACTIVATION].start + 4 + (i - 17) * 84;
            let pair = core.pairs.get(&s(item, 0)).ok_or("missing core")?;
            put16(&mut blank, act + 8, pair.subtype);
            blank[act + 18] = 1;
        }
        refs.push((bank, k, at));
    }
    let pair_order = [(0, 1), (0, 2), (1, 0), (1, 2), (2, 0), (2, 1)];
    let scope = EquipScope::EquipmentScrollsAndCores;
    let check_bytes = |plain: &[u8], pos: &Positions| {
        prepare_reviewed_loadout_equip(
            plain,
            pos,
            BTreeMap::new(),
            &gear,
            scope,
            Some(&core),
            crate::sha256_hex(&source),
        )
    };
    let resolve = |p: &[u8], j: usize| {
        let (bank, k, _) = refs[j];
        make_ref(p, bank, k)
    };
    let mut results = vec![];
    let mut selectors = vec![];
    let selector_fields = [0xf39d4f09, 0x6b52db66, CORES];
    let selector_blob = |p: &[u8]| {
        let mut v = vec![];
        for field in selector_fields {
            let span = &ranges[&field];
            v.extend_from_slice(&p[span.start - 8..span.end]);
        }
        v
    };
    let profiles = [
        [142, 25, 50, 200, 130, 25, 40],
        [142, 55, 50, 170, 130, 25, 40],
    ];
    let mut baselines = vec![];
    for (attr, values) in profiles.iter().enumerate() {
        assert_eq!(values.iter().sum::<u32>(), 612);
        let mut plain = blank.clone();
        for (j, v) in values.iter().enumerate() {
            u32_at(&mut plain, attrs.start + 4 * j, *v);
        }
        patch_user_checksum(&mut plain)?;
        let mut first = Positions::default();
        for i in 2..8 {
            first[i + 22] = Some(resolve(&plain, 18 + i)?);
        }
        first[13] = Some(resolve(&plain, 16)?);
        let (start_plan, first_preview) = check_bytes(&plain, &first)?;
        assert_eq!(first_preview.soul_cores_changed, 6);
        let start = apply_loadout_equip(&plain, &start_plan)?.plaintext;
        verify_user_checksum(&start)?;
        let before = crate::sha256_hex(&start);
        let mut test = CorePositions::default();
        for (i, entry) in test.iter_mut().enumerate() {
            *entry = Some(resolve(&start, if i < 2 { 17 + i } else { 18 + i })?);
        }
        assert!(validate_core_equip(&start, &test, &core)?);
        let mut bad = test.clone();
        bad[0] = bad[7].clone();
        assert_eq!(
            validate_core_equip(&start, &bad, &core),
            Err(Blocker::DuplicateIdentity)
        );
        let mut low = start.clone();
        u32_at(&mut low, attrs.start + 24, 39);
        u32_at(&mut low, attrs.start, values[0] + 1);
        patch_user_checksum(&mut low)?;
        assert_eq!(
            validate_core_equip(&low, &test, &core),
            Err(Blocker::InsufficientMagic)
        );
        let mut stale = test.clone();
        stale[0].as_mut().ok_or("missing")?.inventory_key += 1;
        assert_eq!(
            validate_core_equip(&start, &stale, &core),
            Err(Blocker::StaleReview)
        );
        baselines.push(json!([
            attr,
            before,
            crate::sha256_hex(&start[equip + 24..equip + 96])
        ]));
        for mask in 0..32usize {
            for (pair, &(a, b)) in pair_order.iter().enumerate() {
                let mut pos = Positions::default();
                let mut chosen = vec![];
                for (j, entry) in pos[..11].iter_mut().enumerate() {
                    let ix = if (3..8).contains(&j) && (mask >> (j - 3)) & 1 == 1 {
                        j + 8
                    } else {
                        j
                    };
                    *entry = Some(resolve(&start, ix)?);
                    chosen.push(ix);
                }
                pos[13] = Some(resolve(&start, 16)?);
                chosen.push(16);
                for slot in 0..8 {
                    let ix = match slot {
                        0 => 17 + a,
                        1 => 17 + b,
                        _ => 18 + slot,
                    };
                    pos[22 + slot] = Some(resolve(&start, ix)?);
                    chosen.push(ix);
                }
                let (plan, preview) = check_bytes(&start, &pos)?;
                assert_eq!(preview.soul_cores_changed, 2);
                let out = apply_loadout_equip(&start, &plan)?;
                assert_eq!(out.preview, preview);
                let bytes = &out.plaintext;
                verify_user_checksum(bytes)?;
                for at in [8, 0x15c] {
                    assert_eq!(u(bytes, at), revision);
                }
                let result = inspect(bytes, SourceSelection::Active)
                    .map_err(|e| format!("read back {e:?}"))?;
                assert!(result.coverage == Coverage::Complete);
                for (j, &code) in CODES.iter().enumerate() {
                    assert_eq!(
                        result.equipment[0][code as usize] as usize,
                        refs[chosen[j]].1
                    );
                    let expected = if j == 2 { refs[16].1 as u32 } else { EMPTY };
                    assert_eq!(result.equipment[1][code as usize] as u32, expected);
                }
                let serialized = selector_blob(bytes);
                assert_eq!(serialized.len(), 316);
                let tail = [u(bytes, equip + 12 * 8 + 8), u(bytes, equip + 12 * 9 + 8)];
                assert_eq!(
                    &bytes[equip + 12 * 8..equip + 12 * 10],
                    &start[equip + 12 * 8..equip + 12 * 10]
                );
                selectors.push(json!([
                    attr,
                    mask,
                    pair,
                    result.equipment,
                    tail,
                    crate::sha256_hex(&serialized)
                ]));
                let mut spells = vec![];
                for slot in 0..8 {
                    assert_eq!(
                        u(bytes, equip + 12 * slot + 8) as usize,
                        refs[chosen[12 + slot]].1
                    );
                    spells.push(s(bytes, prep + 232 * slot));
                }
                assert_eq!(
                    &bytes[equip + 24..equip + 96],
                    &start[equip + 24..equip + 96]
                );
                let mut read = Vec::new();
                for &ix in &chosen {
                    let at = refs[ix].2;
                    let actual = &bytes[at..at + 232];
                    assert_eq!(actual, &bag[ix]);
                    read.extend_from_slice(actual);
                }
                let mut requested: Vec<_> = chosen[12..]
                    .iter()
                    .enumerate()
                    .map(|(slot, &j)| {
                        let p = &core.pairs[&s(&bag[j], 0)];
                        if slot < 2 {
                            p.yang.id
                        } else {
                            p.yin.id
                        }
                    })
                    .collect();
                let mut seen = spells.clone();
                requested.sort_unstable();
                seen.sort_unstable();
                assert_eq!(seen, requested);
                if (mask == 0 || mask == 31) && pair == 0 {
                    let repeat = apply_loadout_equip(&start, &plan)?;
                    assert_eq!(repeat.plaintext, out.plaintext);
                }
                results.push(json!([
                    attr,
                    mask,
                    pair,
                    chosen,
                    crate::sha256_hex(&read),
                    spells,
                    out.plaintext_sha256
                ]));
            }
            if mask % 8 == 0 {
                eprintln!("verified profile {attr} through mask {mask}");
            }
        }
        assert_eq!(crate::sha256_hex(&start), before);
    }
    assert_eq!(results.len(), 384);
    let log = json!({"scope":"Existing editor functions on in-memory synthetic fixtures with both revision fields. External spirit and learned skill settings are not written or validated here. No player data or disk transaction.",
        "source_sha256":crate::sha256_hex(&source),"tables":core.digests,"attributes":profiles,
        "negative":["duplicate reserved Yin","39 Magic with last Yin","stale inventory key"],
        "baseline_columns":["allocation","source","reserved_six_slots"],"baseline":baselines,
        "columns":["allocation","armor","pair","bag_indices","projection","spells","after"],"rows":results});
    fs::write(
        root.join("records/owned-selectors.json"),
        serde_json::to_vec_pretty(
            &json!({"columns":["allocation","armor","pair","pages","reserved","sha256"],"rows":selectors}),
        )?,
    )?;
    fs::write(
        root.join("records/owned-replay.json"),
        serde_json::to_vec_pretty(&log)?,
    )?;
    Ok(())
}
