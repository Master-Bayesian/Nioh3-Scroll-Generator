//! Rebuild ordinary equipment reward candidates and preview current scroll outcomes.
//! This executable never opens a save, initializes a live adapter or writes to the game.
use nioh3_protected::{app::RoleApplication, save_app::SaveApplication};
use nioh3_worker::{
    engine::{ContextSelection, Engine, Outcome},
    protocol::Request,
    GameFileVersion,
};
use serde_json::{json, Value};
use std::{env, fs, path::PathBuf};

fn run() -> Result<(), String> {
    let root = PathBuf::from(env::var_os("DLC2_WC").ok_or("DLC2_WC")?);
    let work = PathBuf::from(env::var_os("DLC2_RESEARCH").ok_or("DLC2_RESEARCH")?);
    let exe = PathBuf::from(env::var_os("NIOH3_PC30001_EXECUTABLE").ok_or("installed path")?);
    let data = root.join("data");
    let contracts = root.join("packages/contracts");
    let version = GameFileVersion(3, 1, 1, 0);
    let mut engine = Engine::load(
        &data,
        &contracts,
        None,
        ContextSelection::Production(version),
    )
    .map_err(|e| format!("start: {e:?}"))?;
    let Outcome::Reply(_) = engine.dispatch(Request::Handshake { id: "lab".into() }) else {
        return Err("handshake".into());
    };
    let mut scrolls = vec![];
    for seed in [4707, 128959] {
        for rev in [1, 2] {
            let params = json!({"record_type":58884,"playthrough":3,"calamity_extra":false,"seed":seed,"rarity":3,"revision":rev,"level":180,"preservation_threshold":10000,"counter":3,"pity":255});
            let Outcome::Reply(reply) = engine.dispatch(Request::InstalledPreview {
                id: "scroll".into(),
                params: params.clone(),
            }) else {
                return Err("preview".into());
            };
            let c = &reply["result"]["candidate"];
            if !c.is_object() {
                return Err(format!("no candidate {reply}"));
            }
            println!("scroll {seed} {rev} {}", c["masterpiece_grace_id"]);
            if c["seed"] != seed
                || c["mode_mask"] != 1
                || c["rarity"] != 3
                || (seed == 4707
                    && (c["masterpiece_grace_id"] != 52840
                        || c["stage_one_effects"][4]["effect_id"] != 1))
                || (seed == 128959 && !c["masterpiece_grace_id"].is_null())
            {
                return Err(format!("preview check {rev}/{seed}"));
            }
            scrolls.push(json!({"request":params,"stage":c["stage_one_effects"],"grace":c["masterpiece_grace_id"],"mode":c["mode_mask"],"seed":c["seed"],"grade":c["rarity"]}));
        }
    }
    let mut first_clear = vec![];
    for rev in [2, 1] {
        for seed in 1u32..=65536 {
            let params = json!({"record_type":56706,"playthrough":4,"calamity_extra":false,"seed":seed,"rarity":4,"revision":rev,"level":200,"preservation_threshold":0,"counter":0,"pity":0});
            let Outcome::Reply(reply) = engine.dispatch(Request::InstalledPreview {
                id: "ordinary".into(),
                params: params.clone(),
            }) else {
                return Err("ordinary preview".into());
            };
            let c = &reply["result"]["candidate"];
            if !c.is_object() {
                return Err(format!("ordinary no candidate {reply}"));
            }
            if c["record_type"] != 56706 || c["revision"] != rev || c["seed"] != seed {
                return Err("ordinary identity".into());
            }
            let final_lines = c["effects"].as_array().ok_or("finalized list")?;
            if c["mode_mask"] == 1
                && c["rarity"] == 4
                && final_lines.iter().any(|e| e["effect_id"] == 52840)
                && final_lines.iter().all(|e| e["effect_id"] != 1)
            {
                if c["stage_one_effects"][4]["effect_id"] != 52840
                    || c["effects"][4]["effect_id"] != 52840
                    || c["installable"] != true
                {
                    return Err(format!("stage shift: {rev}, {seed}"));
                }
                println!("direct {rev} {seed} {}", c["completion"]["painting"]);
                first_clear.push(json!({"request":params,"result":c}));
                break;
            }
        }
    }
    if first_clear.len() != 2 {
        return Err("no direct outcome".into());
    }
    let digest = engine.context().digest().to_owned();
    engine.shutdown();
    drop(engine);
    let resources =
        nioh3_pc30001::Resources::load(&exe).map_err(|e| format!("resource read: {e:?}"))?;
    let mut normalized = vec![];
    for level in [180, 200, 210] {
        let slot = resources
            .normalize_slot(0xce68, 0, level, false, false)
            .map_err(|e| format!("normalize: {e:?}"))?;
        if slot.group != 0xa953 || slot.value != 0 {
            return Err("unexpected Grace column".into());
        }
        normalized.push(json!({"effect_id":52840,"level":level,"group":slot.group,"roll":slot.roll,"value":slot.value,"category":slot.category}));
    }
    let archive = resources.parameter_digest().to_owned();
    drop(resources);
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
    let mut prior = Vec::new();
    for k in [
        0xc745, 0x2110, 0x8855, 0xa511, 0x46aa, 0xbfd7, 0x35bc, 0xcf1c, 0xc1fa, 0x9bb6, 0x4bf7,
        0x1a8, 0x93a0, 0x21b3, 0x4167, 0xb446, 0x86c0, 0x6c22, 0xcc31, 0xe575, 0x8e1a, 0x72de,
        0x364d, 0x9f24, 0xf49c, 0xf68c, 0x4987, 0x2b98, 0xefed, 0xdef2, 0x9615, 0x8454, 0x9f56,
    ] {
        let want = match k {
            0xc745 | 0x2110 | 0x8855 | 0xa511 | 0x46aa | 0xbfd7 | 0x35bc | 0xcf1c | 0xc1fa
            | 0x9bb6 => vec![0xedde],
            0x4987 => vec![0xce68, 0x53d4],
            0xefed | 0xdef2 | 0x9615 | 0x8454 | 0x9f56 => vec![0x6982],
            _ => vec![0xce68],
        };
        let params = json!({"item_id":k,"rarity":5,"level":200,"plus":30,"difficulty":4,"progress":[9999,9999,9999,9999],"mode_mask":1,"want":want,"limit":1});
        {
            let mut p = params.clone();
            p["difficulty"] = json!(3);
            let v = app
                .direct("save.equipment_seeds", &p)
                .map_err(|e| format!("earlier gear {k:x}: {e:?}"))?;
            if v["seeds"] != 65536 || (want == vec![0xedde] && v["matches"] != 0) {
                return Err(format!("earlier comparison {k:x}"));
            }
            prior.push(json!({"request":p,"result":v}));
        }
        let result = app
            .direct("save.equipment_seeds", &params)
            .map_err(|e| format!("equipment {k:x}: {e:?}"))?;
        println!(
            "equipment {k:x} {} {} {} {}",
            result["matches"],
            result["outcomes"][0]["seed"],
            result["outcomes"][0]["set_bonus_plus"],
            result["generation_context"]
        );
        if result["seeds"] != 65536 || (want == vec![0xedde] && result["matches"] != 3744) {
            return Err(format!("reward checks {k:x}"));
        }
        rows.push(json!({"request":params,"result":result}));
    }
    let out = json!({"version":"3.1.1.0","parameter_digest":archive,"first_clear":first_clear,"normalized":normalized,"generation_context_digest":digest,"equipment":rows,"previous":prior,"scrolls":scrolls,"scope":"Installed resource tables. Separate reward seeds, standard R4 scroll stages, and isolated R3 painting previews. No save input, enemy ownership, farming probability or full inventory claim."});
    fs::write(
        work.join("records/generation-candidates.json"),
        serde_json::to_vec_pretty(&out).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
fn main() -> Result<(), String> {
    run()
}
