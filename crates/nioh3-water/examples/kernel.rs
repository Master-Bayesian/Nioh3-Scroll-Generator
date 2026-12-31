//! Reproducible, dependency-free offline experiment. This file is not linked by Studio.
//! Input per row: partition, categorical slot IDs in order, measured held total.
//! Category ordinals have no metric interpretation. A distance counts mismatched slots.
use std::collections::{BTreeMap, BTreeSet, HashMap};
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

#[inline]
fn match_count(x: &Layout, y: &Layout, d: usize) -> usize {
    x.iter()
        .zip(y)
        .take(d)
        .map(|(a, b)| usize::from(a == b))
        .sum()
}

#[inline]
fn dot(x: &[f64], y: &[f64]) -> f64 {
    let mut s0 = 0.0;
    let mut s1 = 0.0;
    let mut s2 = 0.0;
    let mut s3 = 0.0;
    let n = x.len();
    let mut i = 0;
    while i + 4 <= n {
        s0 += x[i] * y[i];
        s1 += x[i + 1] * y[i + 1];
        s2 += x[i + 2] * y[i + 2];
        s3 += x[i + 3] * y[i + 3];
        i += 4;
    }
    let mut total = (s0 + s2) + (s1 + s3);
    while i < n {
        total += x[i] * y[i];
        i += 1;
    }
    total
}

fn matvec(matrix: &[f64], x: &[f64], out: &mut [f64]) {
    for (row, t) in matrix.chunks_exact(x.len()).zip(out) {
        *t = dot(row, x);
    }
}

/// In-place lower-triangular Cholesky factorization of an r x r symmetric positive-definite matrix.
fn cholesky_in_place(mat: &mut [f64], r: usize) -> Result<(), String> {
    for i in 0..r {
        for j in 0..=i {
            let mut sum = mat[i * r + j];
            let ri = &mat[i * r..i * r + j];
            let rj = &mat[j * r..j * r + j];
            sum -= dot(ri, rj);
            if i == j {
                if sum <= 0.0 || !sum.is_finite() {
                    return Err("cholesky pivot".into());
                }
                mat[i * r + j] = sum.sqrt();
            } else {
                mat[i * r + j] = sum / mat[j * r + j];
            }
        }
    }
    Ok(())
}

/// Solve L L^T x = rhs in place, where `chol` holds lower-triangular L (r x r).
fn cholesky_solve_in_place(chol: &[f64], r: usize, rhs: &mut [f64]) {
    for i in 0..r {
        let mut s = rhs[i];
        let row = &chol[i * r..i * r + i];
        s -= dot(row, &rhs[..i]);
        rhs[i] = s / chol[i * r + i];
    }
    for i in (0..r).rev() {
        let mut s = rhs[i];
        for j in (i + 1)..r {
            s -= chol[j * r + i] * rhs[j];
        }
        rhs[i] = s / chol[i * r + i];
    }
}

/// Compact indicator factorization A = D + Phi W Phi^T for Additive (K1) and Pair (K2).
/// Features are sorted descending by spectral norm `weight * degree` so the leading
/// prefix `0..r` captures the dominant eigenspace for Woodbury preconditioning.
struct CompactOp {
    n: usize,
    diag: Vec<f64>,
    starts: Vec<usize>,
    indices: Vec<usize>,
    coeff: Vec<f64>,
}

impl CompactOp {
    fn build(train: &[Row], d: usize, include_pairs: bool) -> Self {
        let n = train.len();
        let unit = if include_pairs {
            1.0 / ((d - 1) as f64 * (1.0 + 1.5 * d as f64))
        } else {
            1.0 / (1.0 + d as f64)
        };
        let single_w: i32 = if include_pairs { (d - 1) as i32 } else { 1 };
        let mut ids: HashMap<u64, Vec<usize>> =
            HashMap::with_capacity(if include_pairs { n * 12 } else { n * 2 });
        for (i, r) in train.iter().enumerate() {
            ids.entry(u64::MAX).or_default().push(i);
            for j in 0..d {
                let sk = (1u64 << 60) | ((j as u64) << 16) | u64::from(r.x[j]);
                ids.entry(sk).or_default().push(i);
                if include_pairs {
                    for l in (j + 1)..d {
                        let pk = ((j as u64) << 40)
                            | (u64::from(r.x[j]) << 24)
                            | ((l as u64) << 16)
                            | u64::from(r.x[l]);
                        ids.entry(pk).or_default().push(i);
                    }
                }
            }
        }
        let mut merged: HashMap<Vec<usize>, i32> = HashMap::with_capacity(ids.len() / 2 + 16);
        for (id, sup) in ids {
            let w = if id >= (1u64 << 60) { single_w } else { 1 };
            *merged.entry(sup).or_insert(0) += w;
        }
        let mut diag = vec![LAMBDA; n];
        let mut nonsing: Vec<(Vec<usize>, f64)> = Vec::new();
        for (sup, w) in merged {
            if sup.len() == 1 {
                diag[sup[0]] += f64::from(w) * unit;
            } else {
                nonsing.push((sup, f64::from(w) * unit));
            }
        }
        nonsing.sort_unstable_by(|a, b| {
            // A total order is required at the preconditioner cutoff as well
            // as during floating-point accumulation in the compact operator.
            (b.1 * b.0.len() as f64)
                .total_cmp(&(a.1 * a.0.len() as f64))
                .then_with(|| a.0.cmp(&b.0))
        });
        let mut starts = Vec::with_capacity(nonsing.len() + 1);
        let mut indices = Vec::with_capacity(nonsing.iter().map(|(s, _)| s.len()).sum());
        let mut coeff = Vec::with_capacity(nonsing.len());
        starts.push(0);
        for (sup, c) in nonsing {
            indices.extend_from_slice(&sup);
            starts.push(indices.len());
            coeff.push(c);
        }
        Self {
            n,
            diag,
            starts,
            indices,
            coeff,
        }
    }

    fn apply(&self, x: &[f64], out: &mut [f64]) {
        for i in 0..self.n {
            out[i] = self.diag[i] * x[i];
        }
        for j in 0..self.coeff.len() {
            let idx = &self.indices[self.starts[j]..self.starts[j + 1]];
            let mut a = 0.0;
            for &i in idx {
                a += x[i];
            }
            a *= self.coeff[j];
            for &i in idx {
                out[i] += a;
            }
        }
    }
}

struct WoodburyPrecond {
    n: usize,
    r: usize,
    inv_diag: Vec<f64>,
    chol: Vec<f64>,
}

impl WoodburyPrecond {
    fn build(op: &CompactOp, r: usize) -> Result<Self, String> {
        let n = op.n;
        let r = r.min(op.coeff.len());
        let inv_diag: Vec<f64> = op.diag.iter().map(|&d| 1.0 / d).collect();
        let mut row_heavy: Vec<Vec<usize>> = vec![Vec::new(); n];
        for f in 0..r {
            for &row in &op.indices[op.starts[f]..op.starts[f + 1]] {
                row_heavy[row].push(f);
            }
        }
        let mut mat = vec![0.0f64; r * r];
        for f in 0..r {
            mat[f * r + f] = 1.0 / op.coeff[f];
        }
        for row in 0..n {
            let w = inv_diag[row];
            let feats = &row_heavy[row];
            for (ia, &a) in feats.iter().enumerate() {
                let row_a = &mut mat[a * r..];
                for &b in &feats[ia..] {
                    row_a[b] += w;
                }
            }
        }
        for i in 0..r {
            for j in 0..i {
                mat[i * r + j] = mat[j * r + i];
            }
        }
        cholesky_in_place(&mut mat, r)?;
        Ok(Self {
            n,
            r,
            inv_diag,
            chol: mat,
        })
    }

    fn apply(&self, op: &CompactOp, rhs: &[f64], out: &mut [f64], buf: &mut [f64]) {
        for i in 0..self.n {
            out[i] = self.inv_diag[i] * rhs[i];
        }
        for (f, slot) in buf.iter_mut().enumerate().take(self.r) {
            let mut s = 0.0;
            for &i in &op.indices[op.starts[f]..op.starts[f + 1]] {
                s += out[i];
            }
            *slot = s;
        }
        cholesky_solve_in_place(&self.chol, self.r, buf);
        for (f, &zf) in buf.iter().enumerate().take(self.r) {
            for &i in &op.indices[op.starts[f]..op.starts[f + 1]] {
                out[i] -= self.inv_diag[i] * zf;
            }
        }
    }
}

/// Deterministic Nystrom Woodbury preconditioner for the dense Gaussian kernel K3:
/// M = lambda I + U W_S^{-1} U^T, with r <= 256 evenly-spaced landmarks.
struct NystromPrecond {
    n: usize,
    r: usize,
    u_cols: Vec<f64>, // r x n (row-major by landmark for contiguous dot/axpy)
    chol: Vec<f64>,   // r x r lower Cholesky of W_S + (1/lambda) U^T U
}

impl NystromPrecond {
    fn build(gram: &[f64], n: usize, r: usize) -> Result<Self, String> {
        let r = r.min(n);
        let landmarks: Vec<usize> = (0..r).map(|i| i * n / r).collect();
        let mut u_cols = vec![0.0f64; r * n];
        for (a, &la) in landmarks.iter().enumerate() {
            let src = &gram[la * n..(la + 1) * n];
            let dst = &mut u_cols[a * n..(a + 1) * n];
            dst.copy_from_slice(src);
            // Gram diagonal includes +LAMBDA; U is raw K_{:, S}
            dst[la] -= LAMBDA;
        }
        let inv_lam = 1.0 / LAMBDA;
        let mut mat = vec![0.0f64; r * r];
        for a in 0..r {
            let ua = &u_cols[a * n..(a + 1) * n];
            let la = landmarks[a];
            for b in 0..=a {
                let ub = &u_cols[b * n..(b + 1) * n];
                let lb = landmarks[b];
                let w_ab = if a == b {
                    1.0 + 1e-8
                } else {
                    gram[la * n + lb]
                };
                let val = w_ab + inv_lam * dot(ua, ub);
                mat[a * r + b] = val;
                mat[b * r + a] = val;
            }
        }
        cholesky_in_place(&mut mat, r)?;
        Ok(Self {
            n,
            r,
            u_cols,
            chol: mat,
        })
    }

    fn apply(&self, rhs: &[f64], out: &mut [f64], buf: &mut [f64]) {
        let inv_lam = 1.0 / LAMBDA;
        for (a, slot) in buf.iter_mut().enumerate().take(self.r) {
            *slot = dot(&self.u_cols[a * self.n..(a + 1) * self.n], rhs);
        }
        cholesky_solve_in_place(&self.chol, self.r, buf);
        for i in 0..self.n {
            out[i] = inv_lam * rhs[i];
        }
        let scale = inv_lam * inv_lam;
        for (a, &ba) in buf.iter().enumerate().take(self.r) {
            let c = scale * ba;
            let ua = &self.u_cols[a * self.n..(a + 1) * self.n];
            for i in 0..self.n {
                out[i] -= c * ua[i];
            }
        }
    }
}

fn solve_pcg_generic<F, P>(
    n: usize,
    b: &[f64],
    mut apply_a: F,
    mut apply_pre: P,
) -> Result<(Vec<f64>, usize, f64), String>
where
    F: FnMut(&[f64], &mut [f64]),
    P: FnMut(&[f64], &mut [f64]),
{
    let b_sq = dot(b, b);
    let norm = b_sq.sqrt().max(1.0);
    let tol_sq = (norm * 1e-9).powi(2);
    let mut x = vec![0.0; n];
    let mut r = b.to_vec();
    let mut z = vec![0.0; n];
    apply_pre(&r, &mut z);
    let mut p = z.clone();
    let mut q = vec![0.0; n];
    let mut rz = dot(&r, &z);
    let mut iterations = 0;
    while dot(&r, &r) > tol_sq && iterations < 4000 {
        apply_a(&p, &mut q);
        let denom = dot(&p, &q);
        if denom <= 0.0 || !denom.is_finite() {
            return Err("invalid system".into());
        }
        let step = rz / denom;
        for j in 0..n {
            x[j] += step * p[j];
            r[j] -= step * q[j];
        }
        iterations += 1;
        if dot(&r, &r) <= tol_sq {
            break;
        }
        apply_pre(&r, &mut z);
        let rz_next = dot(&r, &z);
        if !rz_next.is_finite() || rz <= 0.0 {
            return Err("invalid preconditioner".into());
        }
        let beta = rz_next / rz;
        for j in 0..n {
            p[j] = z[j] + beta * p[j];
        }
        rz = rz_next;
    }
    apply_a(&x, &mut q);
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
    Ok((x, iterations, relative))
}

// Solve the positive-definite regularized Gram system using exact structure-aware
// solvers (primal Woodbury for Additive, spectral Woodbury PCG for Pair, and
// Nystrom Woodbury PCG for Gaussian), verifying the true relative residual.
fn fit(train: &[Row], d: usize, k: Kernel) -> Result<(f64, Vec<f64>, usize, f64), String> {
    let n = train.len();
    if !(2..=5000).contains(&n) || !(2..=MAX_D).contains(&d) {
        return Err("domain".into());
    }
    let mean = train.iter().map(|r| f64::from(r.y)).sum::<f64>() / (n as f64);
    let b: Vec<_> = train.iter().map(|t| f64::from(t.y) - mean).collect();

    match k {
        Kernel::Additive => {
            let op = CompactOp::build(train, d, false);
            let m = op.coeff.len();
            if m <= 1200 && m > 0 {
                // Direct exact Woodbury solve in the compact feature space (1 step!)
                let pre = WoodburyPrecond::build(&op, m)?;
                let mut x = vec![0.0; n];
                let mut buf = vec![0.0; pre.r];
                pre.apply(&op, &b, &mut x, &mut buf);
                let mut q = vec![0.0; n];
                op.apply(&x, &mut q);
                let norm = dot(&b, &b).sqrt().max(1.0);
                let relative = q
                    .iter()
                    .zip(&b)
                    .map(|(i, j)| (i - j).powi(2))
                    .sum::<f64>()
                    .sqrt()
                    / norm;
                if !(0.0..=1e-7).contains(&relative) {
                    return Err(format!("residual {relative}"));
                }
                Ok((mean, x, 1, relative))
            } else {
                let r = m.min(256);
                let pre = WoodburyPrecond::build(&op, r)?;
                let mut buf = vec![0.0; pre.r];
                let (x, it, rel) = solve_pcg_generic(
                    n,
                    &b,
                    |p, q| op.apply(p, q),
                    |rv, zv| pre.apply(&op, rv, zv, &mut buf),
                )?;
                Ok((mean, x, it, rel))
            }
        }
        Kernel::Pair => {
            let op = CompactOp::build(train, d, true);
            let r = op.coeff.len().min(400);
            if r > 0 {
                let pre = WoodburyPrecond::build(&op, r)?;
                let mut buf = vec![0.0; pre.r];
                let (x, it, rel) = solve_pcg_generic(
                    n,
                    &b,
                    |p, q| op.apply(p, q),
                    |rv, zv| pre.apply(&op, rv, zv, &mut buf),
                )?;
                Ok((mean, x, it, rel))
            } else {
                let mut x = vec![0.0; n];
                for i in 0..n {
                    x[i] = b[i] / op.diag[i];
                }
                Ok((mean, x, 1, 0.0))
            }
        }
        Kernel::Gaussian => {
            let mut gram = vec![0.0; n * n];
            let vals: Vec<_> = (0..=d).map(|i| k.value(i, d)).collect();
            for (i, u) in train.iter().enumerate() {
                for (j, v) in train[..i].iter().enumerate() {
                    let val = vals[match_count(&u.x, &v.x, d)];
                    gram[i * n + j] = val;
                    gram[j * n + i] = val;
                }
                gram[i * n + i] = 1.0 + LAMBDA;
            }
            if n >= 64 {
                let r = (n / 4).clamp(32, 256);
                let pre = NystromPrecond::build(&gram, n, r)?;
                let mut buf = vec![0.0; pre.r];
                let (x, it, rel) = solve_pcg_generic(
                    n,
                    &b,
                    |p, q| matvec(&gram, p, q),
                    |rv, zv| pre.apply(rv, zv, &mut buf),
                )?;
                Ok((mean, x, it, rel))
            } else {
                let (x, it, rel) = solve_pcg_generic(
                    n,
                    &b,
                    |p, q| matvec(&gram, p, q),
                    |rv, zv| zv.copy_from_slice(rv),
                )?;
                Ok((mean, x, it, rel))
            }
        }
    }
}

fn predict_batch(
    train: &[Row],
    test: &[Row],
    d: usize,
    k: Kernel,
    alpha: &[f64],
    mean: f64,
) -> Vec<f64> {
    match k {
        Kernel::Additive => {
            let unit = 1.0 / (1.0 + d as f64);
            let mut const_w = 0.0;
            let mut single_w: Vec<HashMap<u16, f64>> = vec![HashMap::new(); d];
            for (r, &a) in train.iter().zip(alpha) {
                const_w += a;
                for (j, map) in single_w.iter_mut().enumerate().take(d) {
                    *map.entry(r.x[j]).or_insert(0.0) += a;
                }
            }
            let base = mean + const_w * unit;
            test.iter()
                .map(|t| {
                    let mut s = base;
                    for (j, map) in single_w.iter().enumerate().take(d) {
                        if let Some(&w) = map.get(&t.x[j]) {
                            s += w * unit;
                        }
                    }
                    s
                })
                .collect()
        }
        Kernel::Pair => {
            let unit = 1.0 / ((d - 1) as f64 * (1.0 + 1.5 * d as f64));
            let single_scale = (d - 1) as f64 * unit;
            let mut const_w = 0.0;
            let mut single_w: Vec<HashMap<u16, f64>> = vec![HashMap::new(); d];
            let mut pair_w: HashMap<u64, f64> = HashMap::with_capacity(train.len() * 12);
            for (r, &a) in train.iter().zip(alpha) {
                const_w += a;
                for (j, map) in single_w.iter_mut().enumerate().take(d) {
                    *map.entry(r.x[j]).or_insert(0.0) += a;
                    for l in (j + 1)..d {
                        let pk = ((j as u64) << 40)
                            | (u64::from(r.x[j]) << 24)
                            | ((l as u64) << 16)
                            | u64::from(r.x[l]);
                        *pair_w.entry(pk).or_insert(0.0) += a;
                    }
                }
            }
            let base = mean + const_w * single_scale;
            test.iter()
                .map(|t| {
                    let mut s = base;
                    for (j, map) in single_w.iter().enumerate().take(d) {
                        if let Some(&w) = map.get(&t.x[j]) {
                            s += w * single_scale;
                        }
                        for l in (j + 1)..d {
                            let pk = ((j as u64) << 40)
                                | (u64::from(t.x[j]) << 24)
                                | ((l as u64) << 16)
                                | u64::from(t.x[l]);
                            if let Some(&w) = pair_w.get(&pk) {
                                s += w * unit;
                            }
                        }
                    }
                    s
                })
                .collect()
        }
        Kernel::Gaussian => {
            let table: Vec<_> = (0..=d).map(|i| k.value(i, d)).collect();
            test.iter()
                .map(|t| {
                    mean + train
                        .iter()
                        .zip(alpha)
                        .map(|(r, a)| a * table[match_count(&r.x, &t.x, d)])
                        .sum::<f64>()
                })
                .collect()
        }
    }
}

#[cfg(test)]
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
            weights.insert((family(i), row.x[i]), f64::from(row.y) - f64::from(base.y));
        }
    }
    test.iter()
        .map(|r| {
            f64::from(base.y)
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
        acc += p * f64::from(y);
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
        if rows.iter().all(|r| r.y == 0) {
            // The blinded stage has predictions, but no observed rank or loss.
            for (i, &id) in order.iter().enumerate() {
                writeln!(
                    self.predictions,
                    "{split},{method},{},{id},{:.12},0,",
                    i + 1,
                    predictions[id]
                )?;
            }
            writeln!(
                self.metrics,
                "{split},{method},{},{iterations},{residual:.4e},{fit_ms:.3},{predict_ms:.3}",
                [""; 12].join(",")
            )?;
            println!("{split:24} {method:12}  masked, metrics withheld");
            return Ok(());
        }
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
            .map(|(r, p)| (f64::from(r.y) - p).abs())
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
        let masked = owned && rows.iter().any(|r| r.stage == 4 && r.y == 0);
        if rows.iter().any(|r| (r.y == 0) != (masked && r.stage == 4)) {
            return Err("unexpected or partially masked labels".into());
        }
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
                let prediction = predict_batch(&train, &test, d, k, &alpha, mean);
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
            let batch = predict_batch(&train, &train[..1], 2, k, &a, mean)[0];
            assert!((val - batch).abs() < 1e-12);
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
