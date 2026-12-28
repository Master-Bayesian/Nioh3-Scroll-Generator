//! Rebuild three combat Graces and a fixed ninja set using the current installed parameter table.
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
    for marker in [0x4fe4u32, 0x71f6, 0x47ec, 0xc279] {
        let items: &[u32] = if marker == 0xc279 {
            &[0x3d2b, 0x3f1b, 0x6eb8, 0x32aa, 0xb90f, 0xadc, 0xe874]
        } else {
            &[
                0x4bf7, 0x4167, 0xc745, 0x2110, 0x8855, 0xa511, 0x46aa, 0x4987, 0x2b98,
            ]
        };
        for &k in items {
            let want = if marker == 0xc279 {
                vec![]
            } else if k == 0x4987 {
                vec![marker, 0x53d4]
            } else {
                vec![marker]
            };
            let params = json!({"item_id":k,"rarity":5,"level":200,"plus":30,"difficulty":4,"progress":[9999,9999,9999,9999],"mode_mask":1,"want":want,"limit":1});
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
            rows.push(json!({"marker":marker,"request":params,"result":result}));
        }
    }
    let out = json!({"version":"3.1.1.0","equipment":rows,"scope":"Three combat graces and a ninja fixed set with optional accessory controls. Each seed belongs to its own item request. No physical inventory, drop probability or live conditions inferred."});
    fs::write(
        work.join("records/combat-equipment.json"),
        serde_json::to_vec_pretty(&out).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
fn main() -> Result<(), String> {
    run()
}
