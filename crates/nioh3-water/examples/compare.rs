//! Standalone timing includes all hand locks, catalog already initialized for hot timings.
use nioh3_water::{solve, Pool};
use std::{env, fs, hint::black_box, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().collect();
    if args.len() != 4 {
        return Err("pass anonymous-pool.json report.json repetitions".into());
    }
    let pool: Pool = serde_json::from_slice(&fs::read(&args[1])?)?;
    let reps = args[3].to_string_lossy().parse::<usize>()?;
    if !(1..=200).contains(&reps) {
        return Err("invalid repetitions".into());
    }
    let start = Instant::now();
    let result = solve(&pool).map_err(|e| format!("{e:?}"))?;
    let cold = start.elapsed().as_micros();
    let mut times = Vec::new();
    for _ in 0..reps {
        let start = Instant::now();
        let run = solve(black_box(&pool)).map_err(|e| format!("{e:?}"))?;
        times.push(start.elapsed().as_micros());
        assert_eq!(run, result);
    }
    let mut sorted = times.clone();
    sorted.sort_unstable();
    println!(
        "covered={} hands={} final={} extensions={} peak={} cold_us={} median_us={} p95_us={}",
        result.covered,
        result.hands.len(),
        result.evaluated,
        result.extensions,
        result.peak,
        cold,
        sorted[reps / 2],
        sorted[(reps * 95).div_ceil(100) - 1]
    );
    fs::write(
        &args[2],
        serde_json::to_vec(&serde_json::json!({"result":result,"cold_us":cold,"hot_us":times}))?,
    )?;
    Ok(())
}
