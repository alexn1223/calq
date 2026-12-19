//! Numeric methods, each returning its own error estimate.

use crate::error::{CalqError, Result};
use std::collections::BinaryHeap;

pub type F<'a> = &'a dyn Fn(f64) -> Result<f64>;

fn binom(n: u32, k: u32) -> f64 {
    (0..k).fold(1.0, |acc, i| acc * f64::from(n - i) / f64::from(i + 1))
}

/// Central-difference estimate of the n-th derivative with step h, and a bound on its
/// rounding noise. Its truncation error is a series in h^2, which is what Richardson
/// extrapolation needs; the noise grows like eps·|f|/h^n and nothing cancels it.
fn central(f: F, x: f64, h: f64, n: u32) -> Result<(f64, f64)> {
    // A step that x + h represents exactly, so the stencil is where we think it is.
    let h = (x + h) - x;
    if h == 0.0 {
        return Err(CalqError::new(
            "the step is below floating-point resolution",
        ));
    }
    let mut s = 0.0;
    let mut mag = 0.0;
    for k in 0..=n {
        let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
        let t = x + (f64::from(n) / 2.0 - f64::from(k)) * h;
        let term = binom(n, k) * f(t)?;
        s += sign * term;
        mag += term.abs();
    }
    let scale = h.powi(n as i32);
    Ok((s / scale, 8.0 * f64::EPSILON * mag / scale))
}

/// Ridders' method from a ladder of first steps, smallest to largest. A first step that
/// grows with |x| alone spans whole periods of sin(x) at x = 100 and converges falsely,
/// so no single step is trusted: neighbouring runs must agree, and the pair that agrees
/// best wins. Its error is the larger run error or their disagreement, whichever is
/// bigger. A kink (abs(x) at 0) is refused: every central difference there is symmetric
/// and would agree on a slope that does not exist.
pub fn derivative(f: F, x: f64, n: u32) -> Result<(f64, f64)> {
    const RUNGS: i32 = 14;
    let top = 0.4 * (1.0 + x.abs());
    let mut runs: Vec<Option<(f64, f64, f64)>> = Vec::new();
    let mut first_err = None;
    for k in (0..RUNGS).rev() {
        let h0 = top / 4f64.powi(k);
        match ridders(f, x, n, h0) {
            Ok((v, e)) => runs.push(Some((v, e, h0))),
            Err(e) => {
                first_err.get_or_insert(e);
                runs.push(None);
            }
        }
    }
    let mut best: Option<(f64, f64, f64)> = None;
    for pair in runs.windows(2) {
        let (Some((a, ea, ha)), Some((b, eb, _))) = (pair[0], pair[1]) else {
            continue;
        };
        let cost = ea.max(eb).max((a - b).abs());
        match best {
            Some((_, c, _)) if cost >= c => {
                if cost > 1e3 * c {
                    break; // past the steps that resolve f: later agreement is false
                }
            }
            _ => best = Some((if ea <= eb { a } else { b }, cost, ha)),
        }
    }
    let Some((d, err, h0)) = best else {
        f(x)?;
        return Err(first_err
            .unwrap_or_else(|| CalqError::new("the derivative could not be estimated here")));
    };
    if kink(f, x, h0 / 40.0)? {
        return Err(CalqError::new(format!(
            "the function is not differentiable at {} (its slope jumps there)",
            super::short(x)
        ))
        .hint("the slopes from the left and from the right differ; try a point beside it"));
    }
    if !d.is_finite() || !err.is_finite() {
        return Err(CalqError::new("the derivative does not exist here"));
    }
    Ok((d, err))
}

/// True when the slope from the left and from the right differ at x: their difference
/// stays the same as the step shrinks, while for a smooth f it shrinks with the step.
fn kink(f: F, x: f64, h: f64) -> Result<bool> {
    let fx = f(x)?;
    let mut prev: Option<f64> = None;
    let mut steady = 0;
    let mut h = h.max(1e-300);
    for _ in 0..4 {
        let (Ok(l), Ok(r)) = (f(x - h), f(x + h)) else {
            return Ok(false);
        };
        let jump = (l - 2.0 * fx + r) / h;
        let noise = 64.0 * f64::EPSILON * (l.abs() + fx.abs() + r.abs()) / h;
        if jump.abs() <= noise {
            return Ok(false);
        }
        if let Some(p) = prev {
            let ratio = jump / p;
            if (0.9..=1.1).contains(&ratio) {
                steady += 1;
            } else {
                return Ok(false);
            }
        }
        prev = Some(jump);
        h /= 4.0;
    }
    Ok(steady == 3)
}

/// Ridders' method (Numerical Recipes `dfridr`), generalised to order 1–4.
fn ridders(f: F, x: f64, n: u32, h0: f64) -> Result<(f64, f64)> {
    const CON: f64 = 1.4;
    const CON2: f64 = CON * CON;
    const NTAB: usize = 12;
    const SAFE: f64 = 2.0;
    let mut h = h0;
    let mut noise_of: Vec<f64> = Vec::with_capacity(NTAB);
    // Shrink the first step until f is defined on the whole stencil (ln near 0).
    let mut first = None;
    for _ in 0..12 {
        match central(f, x, h, n) {
            Ok(v) => {
                first = Some(v);
                break;
            }
            Err(_) => h /= 8.0,
        }
    }
    let first = first.map(|(v, noise)| {
        noise_of.push(noise);
        v
    });
    let Some(first) = first else {
        // Report the function's own error at x itself.
        f(x)?;
        return Err(
            CalqError::new("the function is not defined on both sides of the point")
                .hint("a derivative needs the function defined around the point"),
        );
    };
    let mut a = [[0.0f64; NTAB]; NTAB];
    a[0][0] = first;
    let mut err = f64::INFINITY;
    let mut ans = first;
    for i in 1..NTAB {
        h /= CON;
        let (v, noise) = central(f, x, h, n)?;
        a[0][i] = v;
        noise_of.push(noise);
        let mut fac = CON2;
        for j in 1..=i {
            a[j][i] = (a[j - 1][i] * fac - a[j - 1][i - 1]) / (fac - 1.0);
            fac *= CON2;
            // Extrapolation amplifies the noise of the columns it uses, by at most ~3.
            let floor = 3.0 * noise_of[i];
            let errt = (a[j][i] - a[j - 1][i])
                .abs()
                .max((a[j][i] - a[j - 1][i - 1]).abs())
                .max(floor);
            if errt <= err {
                err = errt;
                ans = a[j][i];
            }
        }
        if (a[i][i] - a[i - 1][i - 1]).abs() >= SAFE * err {
            break;
        }
    }
    if !ans.is_finite() {
        return Err(CalqError::new("the derivative does not exist here"));
    }
    Ok((ans, err))
}

// Gauss–Kronrod 7/15 nodes and weights on [-1, 1] (QUADPACK qk15).
const XGK: [f64; 8] = [
    0.991_455_371_120_812_6,
    0.949_107_912_342_758_5,
    0.864_864_423_359_769_1,
    0.741_531_185_599_394_4,
    0.586_087_235_467_691_1,
    0.405_845_151_377_397_2,
    0.207_784_955_007_898_5,
    0.0,
];
const WGK: [f64; 8] = [
    0.022_935_322_010_529_22,
    0.063_092_092_629_978_55,
    0.104_790_010_322_250_2,
    0.140_653_259_715_525_9,
    0.169_004_726_639_267_9,
    0.190_350_578_064_785_4,
    0.204_432_940_075_298_9,
    0.209_482_141_084_727_8,
];
const WG: [f64; 4] = [
    0.129_484_966_168_869_7,
    0.279_705_391_489_276_7,
    0.381_830_050_505_118_9,
    0.417_959_183_673_469_4,
];

/// (Kronrod estimate, error) on [a, b]: |Kronrod - Gauss|, but never below the rounding
/// of the sum itself (QUADPACK's 50·eps·∫|f| floor).
fn gk15(f: F, a: f64, b: f64) -> Result<(f64, f64)> {
    let c = 0.5 * (a + b);
    let h = 0.5 * (b - a);
    let fc = f(c)?;
    let mut k = fc * WGK[7];
    let mut g = fc * WG[3];
    let mut kabs = fc.abs() * WGK[7];
    for i in 0..7 {
        let dx = h * XGK[i];
        let (l, r) = (f(c - dx)?, f(c + dx)?);
        let s = l + r;
        k += WGK[i] * s;
        kabs += WGK[i] * (l.abs() + r.abs());
        if i % 2 == 1 {
            g += WG[i / 2] * s;
        }
    }
    let err = ((k - g) * h)
        .abs()
        .max(50.0 * f64::EPSILON * (kabs * h).abs());
    Ok((k * h, err))
}

struct Piece {
    a: f64,
    b: f64,
    value: f64,
    err: f64,
}

impl PartialEq for Piece {
    fn eq(&self, o: &Self) -> bool {
        self.err == o.err
    }
}
impl Eq for Piece {}
impl PartialOrd for Piece {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Piece {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.err.total_cmp(&o.err)
    }
}

pub struct Integral {
    pub value: f64,
    pub err: f64,
    pub intervals: usize,
}

const MAX_PIECES: usize = 5000;

/// Adaptive Gauss–Kronrod; infinite bounds are mapped onto finite ones.
pub fn integrate(f: F, a: f64, b: f64) -> Result<Integral> {
    if a.is_nan() || b.is_nan() {
        return Err(CalqError::new("a bound is not a number"));
    }
    if a == b {
        return Ok(Integral {
            value: 0.0,
            err: 0.0,
            intervals: 0,
        });
    }
    if a > b {
        let r = integrate(f, b, a)?;
        return Ok(Integral {
            value: -r.value,
            ..r
        });
    }
    // Finite pieces at growing scales (1, 10, 100, 1000 from the finite end), then a
    // mapped tail. A single mapped range puts few nodes near a peak at x = 50.
    let decades = |from: f64, dir: f64| -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        let mut at = from;
        for w in [1.0, 9.0, 90.0, 900.0] {
            let next = at + dir * w;
            out.push(if dir > 0.0 { (at, next) } else { (next, at) });
            at = next;
        }
        out
    };
    // Refining all the way to t = 1 means the integrand never settles toward infinity.
    let no_settle = || {
        CalqError::new("the integral does not converge toward infinity: the function does not settle down there")
            .hint("calq integrates to infinity only functions that decay (e^(-x), 1/x^2); for oscillating ones like sin(x)/x, integrate to a large finite bound and watch how the result changes")
    };
    let up_tail = |l: f64| {
        move |t: f64| -> Result<f64> {
            let x = l + t / (1.0 - t);
            if !x.is_finite() {
                return Err(no_settle());
            }
            Ok(f(x)? / ((1.0 - t) * (1.0 - t)))
        }
    };
    let down_tail = |u: f64| {
        move |t: f64| -> Result<f64> {
            let x = u - t / (1.0 - t);
            if !x.is_finite() {
                return Err(no_settle());
            }
            Ok(f(x)? / ((1.0 - t) * (1.0 - t)))
        }
    };
    let mut parts: Vec<Integral> = Vec::new();
    let mut tails: Vec<Integral> = Vec::new();
    match (a.is_finite(), b.is_finite()) {
        (true, true) => parts.push(adaptive(f, a, b)?),
        (true, false) => {
            for (p, q) in decades(a, 1.0) {
                parts.push(adaptive(f, p, q)?);
            }
            tails.push(adaptive(&up_tail(a + 1000.0), 0.0, 1.0).map_err(|_| no_settle())?);
        }
        (false, true) => {
            for (p, q) in decades(b, -1.0) {
                parts.push(adaptive(f, p, q)?);
            }
            tails.push(adaptive(&down_tail(b - 1000.0), 0.0, 1.0).map_err(|_| no_settle())?);
        }
        (false, false) => {
            // [-1, 1], then 1..10..100..1000 on each side.
            parts.push(adaptive(f, -1.0, 1.0)?);
            for (p, q) in [(1.0, 10.0), (10.0, 100.0), (100.0, 1000.0)] {
                parts.push(adaptive(f, p, q)?);
                parts.push(adaptive(f, -q, -p)?);
            }
            tails.push(adaptive(&up_tail(1000.0), 0.0, 1.0).map_err(|_| no_settle())?);
            tails.push(adaptive(&down_tail(-1000.0), 0.0, 1.0).map_err(|_| no_settle())?);
        }
    }
    // A tail to infinity must converge like the rest; one that only stops because
    // floating point runs out (sin(x) out to 1e16) has an error out of all proportion.
    let finite: f64 = parts.iter().map(|p| p.value).sum();
    for t in &tails {
        if t.err > 1e-6 * finite.abs().max(t.value.abs()).max(1e-300) {
            return Err(no_settle());
        }
    }
    parts.extend(tails);
    let value: f64 = parts.iter().map(|p| p.value).sum();
    let err: f64 = parts.iter().map(|p| p.err).sum::<f64>() + value.abs() * 4.0 * f64::EPSILON;
    if !value.is_finite() || !err.is_finite() {
        return Err(CalqError::new("the integral is too large or undefined"));
    }
    Ok(Integral {
        value,
        err,
        intervals: parts.iter().map(|p| p.intervals).sum(),
    })
}

fn not_converged() -> CalqError {
    CalqError::new("the integral did not converge").hint(
        "it may diverge, or the function has a singularity in the range; split the range around it",
    )
}

/// Initial uniform panels of every range, so one Gauss–Kronrod panel that happens to see
/// only zeros cannot claim convergence.
const START_PANELS: usize = 16;

fn adaptive(f: F, a: f64, b: f64) -> Result<Integral> {
    let mut heap = BinaryHeap::new();
    let (mut total, mut total_err) = (0.0, 0.0);
    let width = (b - a) / START_PANELS as f64;
    for i in 0..START_PANELS {
        // Both ends from the same formula, so neighbouring panels share them exactly.
        let p = if i == 0 { a } else { a + width * i as f64 };
        let q = if i + 1 == START_PANELS {
            b
        } else {
            a + width * (i + 1) as f64
        };
        let (v, e) = gk15(f, p, q)?;
        total += v;
        total_err += e;
        heap.push(Piece {
            a: p,
            b: q,
            value: v,
            err: e,
        });
    }
    loop {
        let tol = (1e-13 * total.abs()).max(1e-15);
        if total_err <= tol {
            break;
        }
        if heap.len() >= MAX_PIECES {
            if total_err > 1e-3 * total.abs().max(1e-300) {
                return Err(not_converged());
            }
            break;
        }
        let p = heap.pop().expect("a piece");
        let m = 0.5 * (p.a + p.b);
        if m <= p.a || m >= p.b {
            // The interval cannot be split further in floating point.
            heap.push(p);
            if total_err > 1e-3 * total.abs().max(1e-300) {
                return Err(not_converged());
            }
            break;
        }
        // A piece a few floats wide whose halves hit the point where f is undefined
        // (1/sqrt(x) at 0) is kept as it is: its error already covers it.
        // The outer Kronrod nodes sit 0.43% of the width from the ends, so they round
        // onto an end once the piece is a few hundred floats wide.
        let tiny = (p.b - p.a) <= 4096.0 * f64::EPSILON * p.a.abs().max(p.b.abs()).max(1e-300);
        let halves = gk15(f, p.a, m).and_then(|l| Ok((l, gk15(f, m, p.b)?)));
        let ((v1, e1), (v2, e2)) = match halves {
            Ok(h) => h,
            Err(_) if tiny => {
                // Fine for 1/sqrt(x) at 0; a pole like 1/x leaves a large error here.
                heap.push(p);
                if total_err > 1e-3 * total.abs().max(1e-300) {
                    return Err(not_converged());
                }
                break;
            }
            Err(e) => return Err(e),
        };
        total += v1 + v2 - p.value;
        total_err += e1 + e2 - p.err;
        heap.push(Piece {
            a: p.a,
            b: m,
            value: v1,
            err: e1,
        });
        heap.push(Piece {
            a: m,
            b: p.b,
            value: v2,
            err: e2,
        });
    }
    if !total.is_finite() {
        return Err(CalqError::new("the integral is infinite or undefined"));
    }
    // Re-add the pieces so cancellation inside the running sum does not hide error.
    let err: f64 = heap.iter().map(|p| p.err).sum::<f64>() + total.abs() * 4.0 * f64::EPSILON;
    Ok(Integral {
        value: total,
        err,
        intervals: heap.len(),
    })
}

/// Brent's method on a bracket [a, b] with f(a), f(b) of opposite signs.
fn brent(f: F, mut a: f64, mut b: f64, mut fa: f64, mut fb: f64) -> Option<(f64, f64)> {
    if fa.abs() < fb.abs() {
        std::mem::swap(&mut a, &mut b);
        std::mem::swap(&mut fa, &mut fb);
    }
    let (mut c, mut fc) = (a, fa);
    let mut d = b - a;
    let mut mflag = true;
    for _ in 0..200 {
        if fb == 0.0 {
            return Some((b, 0.0));
        }
        let tol = 4.0 * f64::EPSILON * b.abs() + 1e-300;
        if (b - a).abs() <= tol {
            break;
        }
        let mut s = if fa != fc && fb != fc {
            a * fb * fc / ((fa - fb) * (fa - fc))
                + b * fa * fc / ((fb - fa) * (fb - fc))
                + c * fa * fb / ((fc - fa) * (fc - fb))
        } else {
            b - fb * (b - a) / (fb - fa)
        };
        let lo = (3.0 * a + b) / 4.0;
        let between = if lo < b {
            s > lo && s < b
        } else {
            s > b && s < lo
        };
        if !between
            || (mflag && (s - b).abs() >= (b - c).abs() / 2.0)
            || (!mflag && (s - b).abs() >= (c - d).abs() / 2.0)
        {
            s = (a + b) / 2.0;
            mflag = true;
        } else {
            mflag = false;
        }
        let fs = f(s).ok()?;
        d = c;
        c = b;
        fc = fb;
        if fa * fs < 0.0 {
            b = s;
            fb = fs;
        } else {
            a = s;
            fa = fs;
        }
        if fa.abs() < fb.abs() {
            std::mem::swap(&mut a, &mut b);
            std::mem::swap(&mut fa, &mut fb);
        }
    }
    Some((b, (b - a).abs().max(4.0 * f64::EPSILON * b.abs())))
}

pub struct Roots {
    /// (root, error bound)
    pub list: Vec<(f64, f64)>,
    /// Roots were found in neighbouring scan steps, so others may hide between samples.
    pub dense: bool,
    pub step: f64,
}

pub const SCAN_POINTS: usize = 20_000;
const MAX_ROOTS: usize = 1000;

/// Every sign change of f in [lo, hi], refined by Brent. Poles are rejected: a "root"
/// where |f| is larger than at both ends of its bracket is a jump, not a zero.
///
/// Each root's error is the half-width of the zone where f cannot be told from zero:
/// `noise(x)` bounds the rounding error of f at x, and the zone ends where f is larger
/// than its noise, with opposite signs, on both sides. Brent's bracket alone says
/// nothing about that: x^3 - 3x^2 + 3x - 1 is pure noise within 1e-5 of 1.
pub fn roots(f: F, noise: &dyn Fn(f64) -> Option<f64>, lo: f64, hi: f64) -> Result<Roots> {
    let step = (hi - lo) / SCAN_POINTS as f64;
    if !step.is_finite() || step <= 0.0 {
        return Err(
            CalqError::new("the search range is too wide (beyond 1e308)")
                .hint("give a narrower range: solve(…, x, -1e6..1e6)"),
        );
    }
    let mut cand: Vec<(f64, f64, usize)> = Vec::new(); // root, bracket width, scan index
    let mut prev: Option<(f64, f64)> = None;
    let mut zeros_from: Option<f64> = None;
    for i in 0..=SCAN_POINTS {
        let x = if i == SCAN_POINTS {
            hi
        } else {
            lo + step * i as f64
        };
        let Ok(fx) = f(x) else {
            prev = None;
            zeros_from = None;
            continue;
        };
        if fx == 0.0 {
            if let (Some((_, pf)), Some(from)) = (prev, zeros_from) {
                if pf == 0.0 {
                    // A run of exact zeros (underflow): find its end, then refuse.
                    let mut end = x;
                    for j in i + 1..=SCAN_POINTS {
                        let nx = lo + step * j as f64;
                        if f(nx).ok() != Some(0.0) {
                            break;
                        }
                        end = nx;
                    }
                    return Err(zero_run(from, end));
                }
            }
            zeros_from = Some(x);
            cand.push((x, 0.0, i));
            prev = Some((x, fx));
            continue;
        }
        zeros_from = None;
        if let Some((px, pf)) = prev {
            if pf != 0.0 && pf.signum() != fx.signum() {
                if let Some((r, w)) = brent(f, px, x, pf, fx) {
                    let fr = f(r).map(f64::abs).unwrap_or(f64::INFINITY);
                    if fr <= pf.abs().max(fx.abs()) {
                        cand.push((r, w, i));
                    }
                }
            }
        }
        if cand.len() > MAX_ROOTS {
            return Err(CalqError::new(format!(
                "more than {MAX_ROOTS} roots in this range, and roots closer together than the scan step are missed"
            ))
            .hint("narrow the range"));
        }
        prev = Some((x, fx));
    }
    let dense = cand.windows(2).any(|w| w[1].2 <= w[0].2 + 1);
    let mut out: Vec<(f64, f64)> = cand
        .iter()
        .map(|&(r, w, _)| (r, zone(f, noise, r, w, step)))
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.dedup_by(|a, b| (a.0 - b.0).abs() <= a.1 + b.1);
    Ok(Roots {
        list: out,
        dense,
        step,
    })
}

fn zero_run(from: f64, to: f64) -> CalqError {
    CalqError::new(format!(
        "the function is zero to machine precision on the whole stretch {}..{}, so its roots cannot be told apart",
        super::short(from),
        super::short(to)
    ))
    .hint("the values there are too small for floating point (underflow); narrow the range or rescale the equation")
}

/// Half-width of the stretch around r where f is within its noise of zero, at least the
/// bracket width. If f never clears its noise, the scan step is the honest answer.
fn zone(f: F, noise: &dyn Fn(f64) -> Option<f64>, r: f64, bracket: f64, step: f64) -> f64 {
    let floor = bracket.max(4.0 * f64::EPSILON * r.abs()).max(1e-300);
    let mut d = floor;
    while d <= step {
        let (a, b) = (r - d, r + d);
        if let (Ok(fa), Ok(fb), Some(na), Some(nb)) = (f(a), f(b), noise(a), noise(b)) {
            if fa.abs() > na && fb.abs() > nb && fa.signum() != fb.signum() {
                return d;
            }
        }
        d *= 2.0;
    }
    step.max(floor)
}
