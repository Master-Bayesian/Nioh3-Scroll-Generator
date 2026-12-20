use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = "../../packages/contracts/shura-jade-rules.json";
    println!("cargo:rerun-if-changed={path}");
    let rules: serde_json::Value = serde_json::from_str(&fs::read_to_string(path)?)?;
    let mut source = String::new();
    for (constant, field) in [
        ("MIN_DELTA", "minDelta"),
        ("MAX_DELTA", "maxDelta"),
        ("HELD_CAP", "heldCap"),
        ("AVAILABLE_CAP", "availableCap"),
        ("BONUS_PER_TIER", "bonusPerTier"),
    ] {
        let value = rules[field].as_u64().ok_or("missing Jade rule")?;
        source.push_str(&format!("pub const {constant}: u32 = {value};\n"));
    }
    let thresholds: [u32; 100] = serde_json::from_value::<Vec<u32>>(rules["thresholds"].clone())?
        .try_into()
        .map_err(|_| "expected 100 Jade thresholds")?;
    source.push_str(&format!(
        "pub const THRESHOLDS: [u32; 100] = {thresholds:?};\n"
    ));
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?);
    fs::write(out.join("shura_jade_rules.rs"), source)?;
    Ok(())
}
