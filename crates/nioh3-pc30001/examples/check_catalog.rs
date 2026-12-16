//! Compare three locale projections from an owner's exact installed files.
//! The optional output directory must be fresh. It contains private local labels.
use nioh3_pc30001::{Catalog, Locale};
use std::{fs, path::PathBuf};
fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let exe = PathBuf::from(args.next().ok_or("expected Nioh3.exe")?);
    let root = args.next().map(PathBuf::from);
    if let Some(dir) = root.as_ref() {
        fs::create_dir(dir).map_err(|e| e.to_string())?;
    }
    for (tag, key) in [
        ("zh-CN", Locale::Chinese),
        ("en-US", Locale::English),
        ("ja-JP", Locale::Japanese),
    ] {
        let catalog = Catalog::load(&exe, key)?;
        println!(
            "{tag} items={} effects={} cores={} rules={} expanded={} enemies={}",
            catalog.items.len(),
            catalog.effects.len(),
            catalog.items.values().filter(|x| x.core).count(),
            catalog.rules.len(),
            catalog.rules.iter().filter(|r| r.expanded).count(),
            catalog.enemies.len()
        );
        if let Some(dir) = root.as_ref() {
            let data = serde_json::to_vec(&catalog).map_err(|e| e.to_string())?;
            fs::write(dir.join(format!("{tag}.json")), data).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
