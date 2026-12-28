//! Rebuild held weapon alternatives using the current installed parameter table.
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
    for k in [
        0x4007, 0xccbb, 0x8a92, 0xcebb, 0x1d33, 0xb9c8, 0xe31b, 0x8c65, 0xe75f, 0x275d, 0x4355,
        0xd2fd, 0x3d07,
    ] {
        let want = vec![0xce68];
        let params = json!({"item_id":k,"rarity":5,"level":200,"plus":30,"difficulty":4,"progress":[9999,9999,9999,9999],"mode_mask":1,"want":want,"limit":1});
        let result = app
            .direct("save.equipment_seeds", &params)
            .map_err(|e| format!("equipment {k:x}: {e:?}"))?;
        println!(
            "weapon {k:x} {} {}",
            result["matches"], result["outcomes"][0]["seed"]
        );
        if result["seeds"] != 65536 {
            return Err(format!("domain {k:x}"));
        }
        rows.push(json!({"request":params,"result":result}));
    }
    let out = json!({"version":"3.1.1.0","equipment":rows,"scope":"Extra weapon classes. Each seed belongs to its own item request. No physical inventory, drop probability or live conditions inferred."});
    fs::write(
        work.join("records/additional-weapons.json"),
        serde_json::to_vec_pretty(&out).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
fn main() -> Result<(), String> {
    run()
}
