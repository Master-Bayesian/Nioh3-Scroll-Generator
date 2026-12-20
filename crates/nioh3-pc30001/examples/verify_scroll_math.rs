//! Differential check against isolated guest consumers for one pinned build.
use nioh3_pc30001::{Catalog, Locale, Revision};
use serde_json::json;
use std::{env, fs, path::PathBuf};
type Row = (u8, u8, u32, u8, u8, u8, Vec<u16>, [u16; 3], u32);
fn main() -> Result<(), String> {
    let args: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    if args.len() != 2 {
        return Err("expected executable and oracle directory".to_owned());
    }
    let catalog = Catalog::load(&args[0], Locale::English)?;
    let math = &catalog.scrolls;
    let read = |p: &str| fs::read(args[1].join(p)).map_err(|e| e.to_string());
    let levels: Vec<i32> =
        serde_json::from_slice(&read("levels.json")?).map_err(|e| e.to_string())?;
    let cases: Vec<Row> =
        serde_json::from_slice(&read("selection.json")?).map_err(|e| e.to_string())?;
    if levels.len() != 2851 || cases.len() < 64 {
        return Err("incomplete oracle".to_owned());
    }
    let bad = levels
        .iter()
        .enumerate()
        .filter(|(i, v)| math.displayed(*i as i32) != **v)
        .count();
    let mut errors = [0; 5];
    let mut examples = vec![];
    for (ng, ver, seed, attempts, mode, terrain, blocked, keys, draws) in &cases {
        let result = math.select(Revision::read(*ver)?, *ng, *seed, blocked)?;
        let diffs = [
            result.attempts != *attempts,
            result.mode != *mode,
            result.terrain != *terrain,
            result.keys != *keys,
            result.draws != *draws,
        ];
        for (i, state) in diffs.iter().enumerate() {
            errors[i] += usize::from(*state)
        }
        if examples.len() < 4 && diffs.contains(&true) {
            examples.push(json!({"ng":ng,"version":ver,"seed":seed,
        "blocked":blocked,"expected":[attempts,mode,terrain,keys,draws],"actual":result}));
        }
    }
    println!(
        "{}",
        json!({"curve_inputs":levels.len(),"curve_mismatches":bad,"selections":cases.len(),
   "columns":["attempts","mode","terrain","rules","draws"],"differences":errors,"examples":examples})
    );
    if bad + errors.iter().sum::<usize>() != 0 {
        return Err("PC3 differential failed".to_owned());
    }
    Ok(())
}
