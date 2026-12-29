//! Read only synthetic projections, one per array element. No filesystem output.
use nioh3_water::{solve, Pool};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pools: Vec<Pool> = serde_json::from_reader(std::io::stdin().lock())?;
    let mut results = Vec::new();
    for (index, p) in pools.iter().enumerate() {
        results.push(solve(p).map_err(|e| format!("case {index}: {e:?}"))?);
    }
    serde_json::to_writer(std::io::stdout().lock(), &results)?;
    Ok(())
}
