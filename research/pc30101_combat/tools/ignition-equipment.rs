//! Rebuild the fixed Spirit Force Ignition set using the current installed parameter table.
//! This executable never opens a save, initializes a live adapter or writes to the game.
use nioh3_protected::{app::RoleApplication, save_app::SaveApplication};
use nioh3_worker::GameFileVersion;
use serde_json::{json, Value};
use std::{env, fs, path::PathBuf};

fn run() -> Result<(), String> {
    let root = PathBuf::from(env::var_os("DLC2_WC").ok_or("DLC2_WC")?);
    let work = PathBuf::from(env::var_os("DLC2_RESEARCH").ok_or("DLC2_RESEARCH")?);
    let exe = PathBuf::from(env::var_os("NIOH3_PC30001_EXECUTABLE").ok_or("installed path")?);
    let data = root.join("data");
    let contracts = root.join("packages/contracts");
    let version = GameFileVersion(3, 1, 1, 0);
    let mut app = SaveApplication::from_pc30001_with_contract(
        work.join("isolated-generation"),
        &data,
        exe,
        version,
        &contracts,
        None,
    )
    .map_err(|e| format!("tables: {e:?}"))?;
    let mut rows: Vec<Value> = vec![];
    let mut controls = vec![];
    for k in [
        0x4347, 0x87c8, 0xd745, 0xfaf9, 0xb89c, 0xf5bb, 0x1a94, 0xa05e,
    ] {
        let want: Vec<u32> = if k == 0xa05e { vec![0x53d4] } else { vec![] };
        let params = json!({"item_id":k,"rarity":5,"level":200,"plus":30,"difficulty":4,"progress":[9999,9999,9999,9999],"mode_mask":1,"admitted_skills":[0x1A53, 0x805C, 0x9B3B, 0xB84C, 0xFA50],"want":want,"limit":1});
        if k == 0xf5bb || k == 0xa05e {
            let mut empty = params.clone();
            empty["admitted_skills"] = json!([]);
            let rejected = app
                .direct("save.equipment_seeds", &empty)
                .map_err(|e| format!("control {k:x}: {e:?}"))?;
            controls
                .push(json!({"item":k,"matches":rejected["matches"],"empty":rejected["empty"]}));
        }
        let result = app
            .direct("save.equipment_seeds", &params)
            .map_err(|e| format!("equipment {k:x}: {e:?}"))?;
        println!(
            "item {k:x} {} {}",
            result["matches"], result["outcomes"][0]["seed"]
        );
        if result["seeds"] != 65536 || result["outcomes"][0]["seed"].is_null() {
            return Err(format!("domain {k:x}"));
        }
        rows.push(json!({"request":params,"result":result}));
    }
    let out = json!({"version":"3.1.1.0","equipment":rows,"controls":controls,"scope":"Fixed Matchless Resentment pieces. Each seed belongs to its own item request. No physical inventory, drop probability or live conditions inferred."});
    fs::write(
        work.join("records/ignition-equipment.json"),
        serde_json::to_vec_pretty(&out).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
fn main() -> Result<(), String> {
    run()
}
