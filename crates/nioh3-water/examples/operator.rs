//! Export precisely the candidate inputs evaluated at the last join.
//! The output contains only aggregate coordinates and expected score bits.
use nioh3_water::{audit, Pool};
use std::{
    env, fs,
    hint::black_box,
    io::{BufWriter, Write},
    time::Instant,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().collect();
    if args.len() != 4 {
        return Err("usage: operator pool.json scored.csv cpu.json".into());
    }
    let pool: Pool = serde_json::from_slice(&fs::read(&args[1])?)?;
    let (report, trace) = audit::capture(&pool).map_err(|e| format!("{e:?}"))?;
    let mut out = BufWriter::new(fs::File::create(&args[2])?);
    for &input in &trace {
        let (factor, balance) = audit::score(input);
        for x in input {
            write!(&mut out, "{x},")?;
        }
        writeln!(&mut out, "{factor},{balance}")?;
    }
    out.flush()?;
    let mut times = Vec::new();
    let mut result = vec![(0u32, 0u64); trace.len()];
    for i in 0..54 {
        let start = Instant::now();
        for (&input, slot) in black_box(&trace).iter().zip(result.iter_mut()) {
            *slot = audit::score(input);
        }
        black_box(&result);
        let us = start.elapsed().as_secs_f64() * 1e6;
        if i >= 3 {
            times.push(us);
        }
    }
    let mut sorted = times.clone();
    sorted.sort_by(f64::total_cmp);
    let record = serde_json::json!({"rows":report.evaluated,"n":times.len(),"hot_us":times,
        "median_us":sorted[sorted.len()/2],"p95_us":sorted[(sorted.len()*95).div_ceil(100)-1]});
    println!(
        "rows={} median_us={} p95_us={}",
        trace.len(),
        record["median_us"],
        record["p95_us"]
    );
    fs::write(&args[3], serde_json::to_vec_pretty(&record)?)?;
    Ok(())
}
