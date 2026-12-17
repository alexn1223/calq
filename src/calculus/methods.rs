//! Numeric methods, each returning its own error estimate.

use crate::error::{CalqError, Result};
use std::collections::BinaryHeap;

pub type F<'a> = &'a dyn Fn(f64) -> Result<f64>;

fn binom(n: u32, k: u32) -> f64 {
    (0..k).fold(1.0, |acc, i| acc * f64::from(n - i) / f64::from(i + 1))
}

/// Central-difference estimate of the n-th derivative with step h. Its error is a
/// series in h^2, which is what Richardson extrapolation needs.
fn central(f: F, x: f64, h: f64, n: u32) -> Result<f64> {
    let mut s = 0.0;
    for k in 0..=n {
        let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
        let t = x + (f64::from(n) / 2.0 - f64::from(k)) * h;
        s += sign * binom(n, k) * f(t)?;
    }
    Ok(s / h.powi(n as i32))
}

/// Ridders' method, run from two different first steps. The tableau's own estimate can
/// miss rounding noise; two independent runs disagree by about that noise.
pub fn derivative(f: F, x: f64, n: u32) -> Result<(f64, f64)> {
    let h0 = 0.4 * (1.0 + x.abs());
    let (a, ea) = ridders(f, x, n, h0)?;
    let (b, eb) = ridders(f, x, n, h0 * 0.73)?;
    Ok((a, ea.max(eb).max((a - b).abs())))
}

/// Ridders' method (Numerical Recipes `dfridr`), generalised to order 1–4.
fn ridders(f: F, x: f64, n: u32, h0: f64) -> Result<(f64, f64)> {
    const CON: f64 = 1.4;
    const CON2: f64 = CON * CON;
    const NTAB: usize = 12;
    const SAFE: f64 = 2.0;
    let mut h = h0;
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
        a[0][i] = central(f, x, h, n)?;
        let mut fac = CON2;
        for j in 1..=i {
            a[j][i] = (a[j - 1][i] * fac - a[j - 1][i - 1]) / (fac - 1.0);
            fac *= CON2;
            let errt = (a[j][i] - a[j - 1][i])
                .abs()
                .max((a[j][i] - a[j - 1][i - 1]).abs());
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

/// (Kronrod estimate, |Kronrod - Gauss|) on [a, b].
fn gk15(f: F, a: f64, b: f64) -> Result<(f64, f64)> {
    let c = 0.5 * (a + b);
    let h = 0.5 * (b - a);
    let fc = f(c)?;
    let mut k = fc * WGK[7];
    let mut g = fc * WG[3];
    for i in 0..7 {
        let dx = h * XGK[i];
        let s = f(c - dx)? + f(c + dx)?;
        k += WGK[i] * s;
        if i % 2 == 1 {
            g += WG[i / 2] * s;
        }
    }
    Ok((k * h, ((k - g) * h).abs()))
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
    match (a.is_finite(), b.is_finite()) {
        (true, true) => adaptive(f, a, b),
        // [a, inf): x = a + t/(1-t)
        (true, false) => adaptive(
            &|t: f64| {
                let x = a + t / (1.0 - t);
                Ok(f(x)? / ((1.0 - t) * (1.0 - t)))
            },
            0.0,
            1.0,
        ),
        // (-inf, b]: x = b - t/(1-t)
        (false, true) => adaptive(
            &|t: f64| {
                let x = b - t / (1.0 - t);
                Ok(f(x)? / ((1.0 - t) * (1.0 - t)))
            },
            0.0,
            1.0,
        ),
        // (-inf, inf): x = t/(1-t^2)
        (false, false) => adaptive(
            &|t: f64| {
                let d = 1.0 - t * t;
                Ok(f(t / d)? * (1.0 + t * t) / (d * d))
            },
            -1.0,
            1.0,
        ),
    }
}

fn adaptive(f: F, a: f64, b: f64) -> Result<Integral> {
    let (v, e) = gk15(f, a, b)?;
    let mut heap = BinaryHeap::new();
    heap.push(Piece {
        a,
        b,
        value: v,
        err: e,
    });
    let (mut total, mut total_err) = (v, e);
    loop {
        let tol = (1e-13 * total.abs()).max(1e-15);
        if total_err <= tol {
            break;
        }
        if heap.len() >= MAX_PIECES {
            if total_err > 1e-3 * total.abs().max(1e-300) {
                return Err(CalqError::new("the integral did not converge")
                    .hint("it may diverge, or the function has a singularity in the range; split the range around it"));
            }
            break;
        }
        let p = heap.pop().expect("a piece");
        let m = 0.5 * (p.a + p.b);
        if m <= p.a || m >= p.b {
            // The interval cannot be split further in floating point.
            heap.push(p);
            break;
        }
        let (v1, e1) = gk15(f, p.a, m)?;
        let (v2, e2) = gk15(f, m, p.b)?;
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

/// Every sign change of f in [lo, hi], refined by Brent. Poles are rejected: a "root"
/// where |f| is larger than at both ends of its bracket is a jump, not a zero.
pub fn roots(f: F, lo: f64, hi: f64) -> Vec<(f64, f64)> {
    const N: usize = 20_000;
    let step = (hi - lo) / N as f64;
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut prev: Option<(f64, f64)> = None;
    for i in 0..=N {
        let x = if i == N { hi } else { lo + step * i as f64 };
        let Ok(fx) = f(x) else {
            prev = None;
            continue;
        };
        if fx == 0.0 {
            out.push((x, 0.0));
            prev = Some((x, fx));
            continue;
        }
        if let Some((px, pf)) = prev {
            if pf != 0.0 && pf.signum() != fx.signum() {
                if let Some((r, e)) = brent(f, px, x, pf, fx) {
                    let fr = f(r).map(f64::abs).unwrap_or(f64::INFINITY);
                    if fr <= pf.abs().max(fx.abs()) {
                        out.push((r, e));
                    }
                }
            }
        }
        prev = Some((x, fx));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.dedup_by(|a, b| (a.0 - b.0).abs() <= a.1 + b.1 + 1e-12 * b.0.abs());
    out
}
