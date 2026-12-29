//! Compare the installed tables and the real record reader with independent numeric controls.
//! No item bytes, names, identifiers or file paths are written to the result.
use nioh3_pc30001::{
    combat::{
        hit::Correction,
        item::{Items, Record, Stats},
        Result,
    },
    Resources,
};
use serde_json::{json, Value};
use std::{fs, path::Path};

fn compare(items: &Items<'_>, b: &Record, kind: &str) -> Result<Value> {
    let c = items.coordinate(b, kind == "scroll")?;
    let coord = [c.level, c.plus];
    Ok(match kind {
        "weapon" => {
            let a = items.weapon(b, false)?;
            let z = items.weapon(b, true)?;
            json!([
                kind,
                [
                    a.base,
                    z.base,
                    a.mask,
                    a.extra,
                    a.granted,
                    z.granted,
                    a.intrinsic,
                    z.intrinsic
                ],
                coord,
                items.requirements(b)?
            ])
        }
        "core" => json!([kind, items.core(b)?, coord]),
        "scroll" => json!([kind, items.scroll(b)?]),
        "armor" => json!([kind, items.armor(b)?, coord]),
        _ => Value::Null,
    })
}

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() != 5 {
        return Err("expected installed executable, records, controls and report".into());
    }
    let resources = Resources::load(Path::new(&args[1]))?;
    let records: Value = serde_json::from_slice(&fs::read(&args[2])?)?;
    let controls: Value = serde_json::from_slice(&fs::read(&args[3])?)?;
    let stats: Stats = serde_json::from_value(controls["attributes"].clone())?;
    let stage = match controls["stage"].as_u64() {
        Some(5) => 1,
        Some(15) => 2,
        Some(30) => 3,
        Some(100) => 4,
        Some(120) => 5,
        _ => return Err("invalid progression cap".into()),
    };
    let items = Items::read(&resources, stage, stats).map_err(|e| format!("{e:?}"))?;
    let mut failures = Vec::new();
    let mut counts = std::collections::BTreeMap::new();
    for (k, expected) in controls["rows"].as_object().ok_or("missing controls")? {
        let index = k.parse::<usize>()?;
        let raw = records["rows"][index]["raw"]
            .as_str()
            .ok_or("missing row")?;
        if raw.len() != 464 || !raw.is_ascii() {
            return Err("invalid row size".into());
        }
        let mut b = [0; 232];
        for (i, x) in b.iter_mut().enumerate() {
            *x = u8::from_str_radix(&raw[i * 2..i * 2 + 2], 16)?;
        }
        let kind = expected[0].as_str().ok_or("missing kind")?;
        let actual = compare(&items, &b, kind).unwrap_or_else(|e| json!(format!("{e:?}")));
        *counts.entry(kind).or_insert(0u32) += 1;
        if actual != *expected {
            failures.push(json!([index, expected, actual]));
        }
    }
    let corr = Correction::read(&resources).map_err(|e| format!("correction {e:?}"))?;
    let mut curves = Vec::new();
    for x in [10, 500, 1400, 2636, 3300, 3950, 4177, 8000] {
        curves.push(json!([
            x,
            corr.coefficient(x),
            corr.physical(18, x, 2636).map_err(|e| format!("{e:?}"))?
        ]));
    }
    println!("checked {counts:?} differences={}", failures.len());
    fs::write(
        &args[4],
        serde_json::to_vec(&json!({"counts":counts,"differences":failures,"curve":curves}))?,
    )?;
    if failures.is_empty() {
        Ok(())
    } else {
        Err("row differences".into())
    }
}
