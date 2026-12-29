//! Reproducible, dependency-free offline experiment. This file is not linked by Studio.
//! Input per row: partition, categorical slot IDs in order, measured held total.
//! Category ordinals have no metric interpretation. A distance counts mismatched slots.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::time::Instant;
use std::{env, fs, io};

const MAX_D: usize = 13;
const LAMBDA: f64 = 0.01;
const RHO: f64 = 0.75;
type Layout = [u16; MAX_D];

#[derive(Clone, Copy)]
struct Row {
    stage: u16,
    x: Layout,
    y: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kernel {
    Additive,
    Pair,
    Gaussian,
}
impl Kernel {
    fn value(self, matches: usize, d: usize) -> f64 {
        let (m, n) = (matches as f64, d as f64);
        match self {
            Self::Additive => (1.0 + m) / (1.0 + n),
            Self::Pair => (1.0 + m + 0.5 * m * (m - 1.0) / (n - 1.0)) / (1.0 + 1.5 * n),
            Self::Gaussian => RHO.powi((d - matches) as i32),
        }
    }
}

fn match_count(x: &Layout, y: &Layout, d: usize) -> usize {
    x.iter()
        .zip(y)
        .take(d)
        .map(|(a, b)| usize::from(a == b))
        .sum()
}

fn dot(x: &[f64], y: &[f64]) -> f64 {
    x.iter().zip(y).map(|(a, b)| a * b).sum()
}

fn matvec(matrix: &[f64], x: &[f64], out: &mut [f64]) {
    for (row, t) in matrix.chunks_exact(x.len()).zip(out) {
        *t = dot(row, x);
    }
}

// Solve the positive-definite regularized Gram system by conjugate gradients.
// Check the actual residual, not just the iteratively accumulated estimate.
fn fit(train: &[Row], d: usize, k: Kernel) -> Result<(f64, Vec<f64>, usize, f64), String> {
    let n = train.len();
    if !(2..=5000).contains(&n) || !(2..=MAX_D).contains(&d) {
        return Err("domain".into());
    }
    let mut gram = vec![0.0; n * n];
    let mean = train.iter().map(|r| r.y as f64).sum::<f64>() / (n as f64);
    let vals: Vec<_> = (0..=d).map(|i| k.value(i, d)).collect();
    for (i, u) in train.iter().enumerate() {
        for (j, v) in train[..i].iter().enumerate() {
            let val = vals[match_count(&u.x, &v.x, d)];
            gram[i * n + j] = val;
            gram[j * n + i] = val;
        }
        gram[i * n + i] = 1.0 + LAMBDA;
    }
    let b: Vec<_> = train.iter().map(|t| t.y as f64 - mean).collect();
    let mut delta = b.clone();
    let mut p = delta.clone();
    let mut result = vec![0.0; n];
    let mut q = vec![0.0; n];
    let mut sq = dot(&b, &b);
    let norm = sq.sqrt().max(1.0);
    let mut iterations = 0;
    while sq.sqrt() > norm * 1e-9 && iterations < 4000 {
        matvec(&gram, &p, &mut q);
        let denom = dot(&p, &q);
        if denom <= 0.0 || !denom.is_finite() {
            return Err("invalid system".into());
        }
        let step = sq / denom;
        for j in 0..n {
            result[j] += step * p[j];
            delta[j] -= step * q[j];
        }
        let next = dot(&delta, &delta);
        for j in 0..n {
            p[j] = delta[j] + (next / sq) * p[j];
        }
        sq = next;
        iterations += 1;
    }
    matvec(&gram, &result, &mut q);
    let relative = q
        .iter()
        .zip(b)
        .map(|(i, j)| (i - j).powi(2))
        .sum::<f64>()
        .sqrt()
        / norm;
    if !(0.0..=1e-7).contains(&relative) {
        return Err(format!("residual {relative}"));
    }
    Ok((mean, result, iterations, relative))
}

fn predict(train: &[Row], x: &Layout, d: usize, table: &[f64], alpha: &[f64], mean: f64) -> f64 {
    mean + train
        .iter()
        .zip(alpha)
        .map(|(t, a)| a * table[match_count(&t.x, x, d)])
        .sum::<f64>()
}

// Item-only comparator. Charge the observed single substitution difference once,
// in the correct hand. Paired accessory and core slots share substitution evidence.
fn item_baseline(train: &[Row], test: &[Row]) -> Vec<f64> {
    let base = train[0];
    let family = |i: usize| match i {
        9 => 8,
        12 => 11,
        other => other,
    };
    let mut weights = BTreeMap::new();
    for row in train.iter().skip(1).filter(|r| r.stage == 0) {
        let mut changes = (0..MAX_D).filter(|&i| base.x[i] != row.x[i]);
        if let Some(i) = changes.next() {
            assert!(changes.next().is_none());
            weights.insert((family(i), row.x[i]), row.y as f64 - base.y as f64);
        }
    }
    test.iter()
        .map(|r| {
            base.y as f64
                + (0..MAX_D)
                    .filter(|&i| r.x[i] != base.x[i])
                    .map(|i| {
                        weights
                            .get(&(family(i), r.x[i]))
                            .copied()
                            .unwrap_or_default()
                    })
                    .sum::<f64>()
        })
        .collect()
}

fn load(path: &Path, d: usize) -> io::Result<Vec<Row>> {
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for line in fs::read_to_string(path)?.lines() {
        let fields = line
            .split(',')
            .map(str::parse::<u32>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(io::Error::other)?;
        if fields.len() != d + 2 || fields[0] > 4 {
            return Err(io::Error::other("invalid record"));
        }
        let mut x = [0; MAX_D];
        for (a, &b) in x.iter_mut().zip(&fields[1..=d]) {
            *a = b.try_into().map_err(io::Error::other)?;
        }
        if !seen.insert(x) {
            return Err(io::Error::other("duplicate feature vector"));
        }
        rows.push(Row {
            stage: fields[0] as u16,
            x,
            y: fields[d + 1],
        });
    }
    Ok(rows)
}

// Expected best total of a uniform draw of k distinct entries, no Monte Carlo noise.
fn expected_best(test: &[Row], k: usize) -> f64 {
    let n = test.len();
    let mut sorted: Vec<_> = test.iter().map(|t| t.y).collect();
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    let mut p = k as f64 / n as f64;
    let mut acc = 0.0;
    for (i, &y) in sorted.iter().take(n - k + 1).enumerate() {
        acc += p * y as f64;
        if i < n - k {
            p *= (n - i - k) as f64 / (n - i - 1) as f64;
        }
    }
    acc
}

struct Report {
    metrics: String,
    predictions: String,
}
impl Report {
    fn collect(
        &mut self,
        split: &str,
        method: &str,
        rows: &[Row],
        predictions: &[f64],
        timing: (usize, f64, f64, f64),
    ) -> std::fmt::Result {
        let (iterations, residual, fit_ms, predict_ms) = timing;
        let mut order: Vec<usize> = (0..rows.len()).collect();
        assert_eq!(rows.len(), predictions.len());
        assert!(predictions.iter().all(|n| n.is_finite()));
        order.sort_unstable_by(|&i, &j| {
            predictions[j]
                .total_cmp(&predictions[i])
                .then(rows[i].x.cmp(&rows[j].x))
        });
        let y = |&i: &usize| rows[i].y;
        let best = order.iter().map(y).max().ok_or(std::fmt::Error)?;
        let rank = 1 + order
            .iter()
            .position(|i| y(i) == best)
            .ok_or(std::fmt::Error)?;
        let top = |k| order.iter().take(k).map(y).max().unwrap_or_default();
        let mae = rows
            .iter()
            .zip(predictions)
            .map(|(r, p)| (r.y as f64 - p).abs())
            .sum::<f64>()
            / rows.len() as f64;
        let mut prefix = 0;
        for (i, &id) in order.iter().enumerate() {
            prefix = prefix.max(rows[id].y);
            writeln!(
                self.predictions,
                "{split},{method},{},{id},{:.12},{},{}",
                i + 1,
                predictions[id],
                rows[id].y,
                prefix
            )?;
        }
        writeln!(self.metrics,"{split},{method},{best},{rank},{},{},{},{},{},{},{mae:.4},{:.2},{:.2},{:.2},{iterations},{residual:.4e},{fit_ms:.3},{predict_ms:.3}",
            top(1),top(8),top(32),best-top(1),best-top(8),best-top(32),
            expected_best(rows,1),expected_best(rows,8),expected_best(rows,32))?;
        println!("{split:24} {method:12}  target={best:6}  rank={rank:4}  loss@1/8/32={:6}/{:6}/{:6}  fit={fit_ms:7.1}ms  score={predict_ms:6.2}ms",
            best-top(1),best-top(8),best-top(32));
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = env::args_os()
        .nth(1)
        .ok_or("pass one validated export directory")?;
    let root = Path::new(&root);
    let mut report=Report{
        metrics:"dataset,fold,training,testing,method,target,rank,top1,top8,top32,loss1,loss8,loss32,mae,random1,random8,random32,iterations,residual,fit_ms,predict_ms\n".into(),
        predictions:"dataset,fold,training,testing,method,rank,test_row,prediction,label,best_so_far\n".into()
    };
    for (dataset, d) in [("main", 7), ("control", 7), ("owned", 13)] {
        let owned = dataset == "owned";
        let path = root.join(format!("{dataset}.csv"));
        if owned && !path.exists() {
            continue;
        }
        let rows = load(&path, d)?;
        let folds = if owned && rows.iter().any(|r| r.stage == 4) {
            5
        } else {
            4
        };
        let count: Vec<usize> = (0..folds)
            .map(|i| rows.iter().filter(|r| r.stage == i).count())
            .collect();
        if owned {
            assert_eq!(&count[..4], &[990, 441, 1360, 301]);
            if folds == 5 {
                assert!((32..=2500).contains(&count[4]));
            }
        } else {
            assert_eq!(count, [96, 96, 96, 96]);
        }
        for fold in u16::from(owned)..folds {
            let train: Vec<Row> = rows
                .iter()
                .filter(|r| {
                    if owned {
                        r.stage < fold
                    } else {
                        r.stage != fold
                    }
                })
                .copied()
                .collect();
            let test: Vec<Row> = rows.iter().filter(|r| r.stage == fold).copied().collect();
            let id = format!("{dataset},{fold},{},{}", train.len(), test.len());
            if owned {
                let start = Instant::now();
                let prediction = item_baseline(&train, &test);
                report.collect(
                    &id,
                    "ItemDelta",
                    &test,
                    &prediction,
                    (0, 0.0, 0.0, start.elapsed().as_secs_f64() * 1000.0),
                )?;
            }
            for k in [Kernel::Additive, Kernel::Pair, Kernel::Gaussian] {
                let start = Instant::now();
                let (mean, alpha, it, res) = fit(&train, d, k)?;
                let fit_ms = start.elapsed().as_secs_f64() * 1000.0;
                let start = Instant::now();
                let table: Vec<_> = (0..=d).map(|i| k.value(i, d)).collect();
                let prediction: Vec<_> = test
                    .iter()
                    .map(|t| predict(&train, &t.x, d, &table, &alpha, mean))
                    .collect();
                let predict_ms = start.elapsed().as_secs_f64() * 1000.0;
                report.collect(
                    &id,
                    &format!("{k:?}"),
                    &test,
                    &prediction,
                    (it, res, fit_ms, predict_ms),
                )?;
            }
        }
    }
    fs::write(root.join("metrics.csv"), report.metrics)?;
    fs::write(root.join("predictions.csv"), report.predictions)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(i: usize) -> Row {
        let mut x = [0; MAX_D];
        x[0] = (i & 1) as u16;
        x[1] = (i >> 1) as u16;
        Row {
            stage: 0,
            x,
            y: if x[0] == x[1] { 11 } else { 1 },
        }
    }
    #[test]
    fn parity_interaction_requires_two_positions() -> Result<(), String> {
        let train: Vec<_> = (0..4).map(sample).collect();
        for k in [Kernel::Additive, Kernel::Pair, Kernel::Gaussian] {
            let (mean, a, _, _) = fit(&train, 2, k)?;
            let table: Vec<_> = (0..=2).map(|m| k.value(m, 2)).collect();
            let val = predict(&train, &train[0].x, 2, &table, &a, mean);
            assert!(if k == Kernel::Additive {
                (val - 6.0).abs() < 1e-7
            } else {
                val > 10.0
            });
        }
        assert!((expected_best(&train, 1) - 6.0).abs() < 1e-7);
        assert!((expected_best(&train, 2) - 28.0 / 3.0).abs() < 1e-7);
        assert_eq!(expected_best(&train, 4), 11.0);
        Ok(())
    }
}
