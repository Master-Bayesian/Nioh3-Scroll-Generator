//! Local-only differential check. Optional positional arguments: executable, REA root.
use nioh3_pc30001::{
    resources::{EnemyDatabase, Table},
    Locale, Resources, Result, Revision,
};
use nioh3_save::sha256_hex;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};
#[path = "parity/b1.rs"]
mod b1;
#[path = "parity/b2.rs"]
mod b2;

fn hex(data: &[u8]) -> String {
    data.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}
fn u16at(x: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([x[i], x[i + 1]])
}
fn u32at(x: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([x[i], x[i + 1], x[i + 2], x[i + 3]])
}
fn u64at(x: &[u8], i: usize) -> u64 {
    u64::from(u32at(x, i)) + (u64::from(u32at(x, i + 4)) << 32)
}
fn ensure(ok: bool, msg: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(msg.to_string())
    }
}
fn read(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).map_err(|e| format!("{} {e}", path.display()))
}
fn evidence(root: &Path, file: &str, sha: &str) -> Result<Value> {
    let bytes = read(&root.join(file))?;
    ensure(sha256_hex(&bytes) == sha, file)?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}
fn verify_table<const W: usize>(table: &Table<W>, path: &Path) -> Result<()> {
    let x = read(path)?;
    ensure(
        x.len() == 8 + table.raw().len() + table.suffix().len()
            && x.starts_with(&[0, 34, 4, 32])
            && u32at(&x, 4) as usize == table.rows().len()
            && x[8..].starts_with(table.raw())
            && x[8..].ends_with(table.suffix()),
        &path.display().to_string(),
    )
}
fn live(r: &Resources, root: &Path, map: &Value) -> Result<()> {
    let dir = root.join("04_live_probe/session_20261217_01/tables");
    verify_table(&r.selector_headers, &dir.join("0xae8.bin"))?;
    verify_table(&r.selector_rows, &dir.join("0xaf0.bin"))?;
    for (name, rev, ord) in [
        ("0xa90", Revision::Original, 159),
        ("0xab8", Revision::Expanded, 855),
    ] {
        let data = read(&dir.join(format!("{name}.bin")))?;
        let rows = r.positions(rev).as_flattened();
        ensure(
            map["manager"][name]["ordinal"] == ord
                && data.len() == 24 + rows.len()
                && u64at(&data, 0).checked_add(rows.len() as u64) == Some(u64at(&data, 8))
                && u64at(&data, 8) == u64at(&data, 16)
                && data[24..] == *rows,
            name,
        )?;
    }
    // 0x130 contains a descriptor, header and open-addressed index, not 196-byte rows.
    let x = read(&dir.join("0x130.bin"))?;
    ensure(
        x.len() == 19136
            && sha256_hex(&x) == "232aceb0297bc3982ae1f796e2f57e51b2f5f52d82c92ead0871534b5b31d672"
            && x[40..44] == [0, 34, 4, 32]
            && u32at(&x, 44) == 1191
            && u32at(&x, 48) == 1191
            && u32at(&x, 52) == 65535
            && u64at(&x, 64) - u64at(&x, 56) == 19064,
        "live skill index header",
    )?;
    let mut seen = BTreeSet::new();
    // collect_pc30001_live.py writes 40 descriptor bytes, 8 row-header
    // bytes and 24 hash-header bytes. Bucket zero is the valid (0, 0) pair.
    let buckets = x[40 + 8 + 24..].as_chunks::<8>().0;
    ensure(buckets.len() == 2383, "skill bucket count")?;
    for entry in buckets {
        let (key, i) = (u32at(entry, 0), u32at(entry, 4));
        if key == 65535 {
            ensure(i == u32::MAX, "empty bucket")?;
            continue;
        }
        ensure(
            seen.insert(i) && u32::from(u16at(r.stone_table_130.row(i as usize)?, 24)) == key,
            "live skill index",
        )?;
    }
    ensure(seen.iter().copied().eq(0..1191), "incomplete skill index")?;
    println!("Live 0xa90 160/160, 0xab8 192/192, 0xae8 7/7, 0xaf0 367/367 byte-exact rows. 0x130 1191/1191 key/index pairs, 2383/2383 buckets (no live row payload).");
    let skills = &map["resources"]["skills"];
    for (key, s) in r.restricted_skills()? {
        let row = &skills["pc30001"][format!("{key:#x}")];
        ensure(
            row == &json!({"route":s.route,"journal":format!("{:#x}",s.journal),"grant_flags":s.grant_flags,"rank":s.rank})
                && !s.parents.is_empty(),
            &format!("restricted skill {key:#x} {row} {s:?}"),
        )?;
    }
    for ((_, tree), ord) in r.skill_trees()?.into_iter().zip(["418", "1076"]) {
        let parents: BTreeMap<_, _> = tree
            .into_iter()
            .map(|(k, p)| {
                (
                    format!("{k:#x}"),
                    p.into_iter().map(|v| format!("{v:#x}")).collect::<Vec<_>>(),
                )
            })
            .collect();
        ensure(json!(parents) == skills["primary_parents"][ord], ord)?;
    }
    let soul = &map["json_audit"]["pc202_soul_menu_prices.json"]["verified_projections"];
    let levels: Vec<_> = r
        .soul_levels()
        .map(|s| [s.value, s.level_cost, s.plus_cost])
        .collect();
    let rarity: Vec<_> = r.soul_rarity_prices().collect();
    let mut cores: Vec<_> = r
        .soul_cores()?
        .iter()
        .map(|c| (c.yokai, c.price_parameter))
        .collect();
    cores.sort_unstable();
    ensure(json!(levels) == soul[0]["new_rows"], "soul levels")?;
    ensure(json!(rarity) == soul[1]["new_rows"], "soul rarity")?;
    ensure(json!(cores) == soul[2]["new_rows"], "soul cores")?;
    let hell: Vec<_> = r
        .hell_martial_skills()
        .map(|s| [s.skill, s.kind, s.minimum])
        .collect();
    ensure(
        json!(hell) == map["resources"]["hell"]["rows"],
        "Hell skills",
    )?;
    let campaign: Vec<_> = r
        .campaign_thresholds()
        .map(|s| [s.key, s.threshold])
        .collect();
    ensure(
        json!(campaign)
            == map["json_audit"]["pc202_forge.json"]["verified_projections"][2]["new_rows"],
        "campaign thresholds",
    )?;
    println!("Verified 50 restricted keys, 99 tree nodes and parent sets, 201 soul levels, 6 grades, 96 cores, 43 Hell skills and 42 campaign thresholds.");
    Ok(())
}

fn captures(r: &Resources, dir: &Path) -> Result<BTreeMap<usize, usize>> {
    verify_table(&r.rank_curve, &dir.join("levels01/curve.bin"))?;
    verify_table(
        &r.optional_multiplier,
        &dir.join("supplement02/opt_rows.bin"),
    )?;
    ensure(
        read(&dir.join("supplement02/bonus_rows.bin"))? == r.bonus_curve.raw(),
        "bonus rows",
    )?;
    // Reconstruct the Sample fixture's page-aligned addresses from capture sizes.
    let mut cursor = 0x38000000usize;
    let mut addresses = BTreeMap::new();
    let mut reserve = |n: usize| {
        let base = cursor;
        cursor += n.next_multiple_of(4096);
        base
    };
    reserve(8 + r.rank_curve.raw().len());
    reserve(64);
    macro_rules! compare {
        ($off:expr,$tbl:expr) => {{
            let d = dir.join(format!("tables01/{:04x}", $off));
            verify_table($tbl, &d.join("rows.bin"))?;
            if $off != 0x70 && $off != 0x90 {
                let data = reserve(8 + $tbl.raw().len() + $tbl.suffix().len());
                let ix = d.join("hash_entries.bin");
                if ix.is_file() {
                    reserve(read(&ix)?.len());
                    reserve(32);
                }
                let header = reserve(64);
                addresses.insert($off, if $off == 0xc8 { data + 8 } else { header });
            }
        }};
    }
    compare!(0x20, &r.conflicts);
    compare!(0x38, r.enemies(EnemyDatabase::Base));
    compare!(0x40, r.enemies(EnemyDatabase::Alternate));
    compare!(0x68, &r.item);
    compare!(0x70, &r.prices);
    compare!(0x90, &r.challenge_control);
    compare!(0xa8, &r.effect_group);
    compare!(0xb0, &r.category);
    compare!(0xb8, &r.category_count_multiplier);
    compare!(0xc0, &r.level_curve);
    compare!(0xc8, &r.effect);
    compare!(0x118, &r.subtype);
    compare!(0x9b0, &r.rarity_roll);
    compare!(0xa80, &r.roster_original);
    compare!(0xa88, &r.terrain_original);
    compare!(0xa98, &r.modes_original);
    compare!(0xaa0, &r.rules_original);
    compare!(0xaa8, &r.roster_expanded);
    compare!(0xab0, &r.terrain_expanded);
    compare!(0xac0, &r.modes_expanded);
    compare!(0xac8, &r.rules_expanded);
    compare!(0xad0, &r.aux);
    compare!(0xad8, &r.auxiliary_ad8);
    compare!(0xae8, &r.selector_headers);
    compare!(0xaf0, &r.selector_rows);
    compare!(0xb10, &r.external_b10);
    println!("Verified 26 tables01 captures, 2 supplement02 and 1 levels01.");
    Ok(addresses)
}
fn main() -> Result<()> {
    let mut args = env::args_os().skip(1).map(PathBuf::from);
    let explicit_exe = args.len() != 0;
    let exe = args
        .next()
        .unwrap_or_else(|| PathBuf::from(r"D:\Steam\steamapps\common\Nioh3\Nioh3.exe"));
    let root = args.next().unwrap_or_else(|| {
        PathBuf::from(r"D:\Nioh3_v080_deliverables\deliverables\dlc2-pc30001-rea-20261217")
    });
    if !explicit_exe && !exe.try_exists().map_err(|e| e.to_string())? {
        println!("SKIP: no pinned installation at {}", exe.display());
        return Ok(());
    }
    let (r, _catalog) = Resources::localized(&exe, Locale::English)?;
    let proof = evidence(
        &root,
        "02_equipment_core/B2_UNICORN_PROOF.json",
        "b6c75e977b998b6f7d805021181014f13e9359ecdac4b49b6a31040d0c177ede",
    )?;
    b2::run(&r, &proof)?;
    let map = evidence(
        &root,
        "02_equipment_core/B2_ARCHIVE_TABLE_MAP.json",
        "10a8fcb4ada3e19692506ead7a4cb9450f257fc6443341d9ed908ef93bb9946b",
    )?;
    live(&r, &root, &map)?;
    let private = root
        .parent()
        .ok_or("REA parent")?
        .join("dlc2-pc30001-port-20261216/private");
    let addresses = captures(&r, &private)?;
    let proof = evidence(
        &root,
        "01_scroll_core/B1_UNICORN_PROOF.json",
        "3110dd50723c3793115c2a0f4ba7552447a2be4dbcd32243f7c91949b568b7e0",
    )?;
    b1::run(&r, &addresses, &proof)?;
    Ok(())
}
