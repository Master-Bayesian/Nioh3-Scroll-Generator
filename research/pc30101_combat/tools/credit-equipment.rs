//! Find concrete ninja records with individual water-related Spirit Force bonuses.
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
    for (group, ids) in [
        (
            0x9554u32,
            vec![
                0x9a65, 0x5e17, 0x162e, 0x5b0a, 0xb25f, 0xeedf, 0x6c21, 0x8ce4,
            ],
        ),
        (
            0x68a5u32,
            vec![
                0x7cb7, 0x7a27, 0x2e03, 0xde70, 0x8ab4, 0x9d2d, 0xb7aa, 0x3b8a, 0xc453,
            ],
        ),
        (
            0xa453u32,
            vec![
                0x9c5e, 0x6475, 0x8213, 0xb6b1, 0xac05, 0x3b10, 0x14ec, 0x7840, 0x3dbf, 0x854d,
                0x388f, 0x757e,
            ],
        ),
    ] {
        for k in [
            0x4347, 0x87c8, 0xd745, 0xfaf9, 0xb89c, 0xf5bb, 0x1a94, 0xa05e, 0xe31b, 0x8c65, 0xf1bd,
            0x8c22,
        ] {
            let want = vec![&ids];
            let params = json!({"item_id":k,"rarity":5,"level":200,"plus":30,"difficulty":4,"progress":[9999,9999,9999,9999],"mode_mask":1,"admitted_skills":[0x1A53, 0x805C, 0x9B3B, 0xB84C, 0xFA50],"want":want,"limit":1});
            let result = app
                .direct("save.equipment_seeds", &params)
                .map_err(|e| format!("equipment {k:x}: {e:?}"))?;
            println!(
                "group {group:x} item {k:x} {} {}",
                result["matches"], result["outcomes"][0]["seed"]
            );
            if result["seeds"] != 65536 || result["matches"].as_u64().is_none() {
                return Err(format!("domain {k:x}"));
            }
            rows.push(json!({"group":group,"request":params,"result":result}));
        }
    }
    let out = json!({"version":"3.1.1.0","equipment":rows,"scope":"Single-group witnesses on twelve ninja records. Each seed belongs to its own item request. No physical inventory, drop probability or live conditions inferred."});
    fs::write(
        work.join("records/credit-equipment.json"),
        serde_json::to_vec_pretty(&out).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
fn main() -> Result<(), String> {
    run()
}
