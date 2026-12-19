//! Units and quantity arithmetic. Quantities are stored in base units
//! (m, kg, s, K, byte; each currency as itself) with exact decimal factors.

use crate::answer::Notes;
use crate::ast::{BinOp, UnitExpr};
use crate::error::{CalqError, Result, did_you_mean};
use crate::num;
use crate::value::{Dims, Quantity};
use rust_decimal::Decimal;

const L: [i8; 5] = [1, 0, 0, 0, 0];
const M: [i8; 5] = [0, 1, 0, 0, 0];
const T: [i8; 5] = [0, 0, 1, 0, 0];
const K: [i8; 5] = [0, 0, 0, 1, 0];
const D: [i8; 5] = [0, 0, 0, 0, 1];
const AREA: [i8; 5] = [2, 0, 0, 0, 0];
const VOL: [i8; 5] = [3, 0, 0, 0, 0];
const SPEED: [i8; 5] = [1, 0, -1, 0, 0];
const RATE: [i8; 5] = [0, 0, -1, 0, 1];

pub struct UnitDef {
    pub names: &'static [&'static str],
    /// How the unit is shown.
    pub symbol: &'static str,
    pub dims: [i8; 5],
    /// base = (value + offset) * num / den
    pub num: &'static str,
    pub den: &'static str,
    pub offset: &'static str,
}

const fn u(
    names: &'static [&'static str],
    symbol: &'static str,
    dims: [i8; 5],
    num: &'static str,
) -> UnitDef {
    UnitDef {
        names,
        symbol,
        dims,
        num,
        den: "1",
        offset: "0",
    }
}

pub static UNITS: &[UnitDef] = &[
    // length
    u(&["m", "meter", "meters", "metre", "metres"], "m", L, "1"),
    u(
        &["km", "kilometer", "kilometers", "kilometre", "kilometres"],
        "km",
        L,
        "1000",
    ),
    u(&["cm"], "cm", L, "0.01"),
    u(&["mm"], "mm", L, "0.001"),
    u(&["um", "µm"], "µm", L, "0.000001"),
    u(&["mi", "mile", "miles"], "mi", L, "1609.344"),
    u(&["yd", "yard", "yards"], "yd", L, "0.9144"),
    u(&["ft", "foot", "feet"], "ft", L, "0.3048"),
    u(&["inch", "inches"], "inch", L, "0.0254"),
    u(&["nmi"], "nmi", L, "1852"),
    // angles: dimensionless, kept only for display and for trig
    u(&["rad", "radian", "radians"], "rad", [0, 0, 0, 0, 0], "1"),
    u(
        &["deg", "degree", "degrees", "°"],
        "deg",
        [0, 0, 0, 0, 0],
        "0.0174532925199432957692369077",
    ),
    // mass
    u(&["kg", "kilogram", "kilograms"], "kg", M, "1"),
    u(&["g", "gram", "grams"], "g", M, "0.001"),
    u(&["mg"], "mg", M, "0.000001"),
    u(&["t", "tonne", "tonnes"], "t", M, "1000"),
    u(&["lb", "lbs", "pound", "pounds"], "lb", M, "0.45359237"),
    u(&["oz", "ounce", "ounces"], "oz", M, "0.028349523125"),
    // volume and area
    u(
        &["l", "L", "liter", "liters", "litre", "litres"],
        "l",
        VOL,
        "0.001",
    ),
    u(&["ml", "mL"], "ml", VOL, "0.000001"),
    u(&["gal", "gallon", "gallons"], "gal", VOL, "0.003785411784"),
    u(&["ha", "hectare", "hectares"], "ha", AREA, "10000"),
    u(&["acre", "acres"], "acre", AREA, "4046.8564224"),
    // time
    u(&["s", "sec", "second", "seconds"], "s", T, "1"),
    u(&["ms"], "ms", T, "0.001"),
    u(&["min", "minute", "minutes"], "min", T, "60"),
    u(&["h", "hr", "hour", "hours"], "h", T, "3600"),
    u(&["day", "days"], "days", T, "86400"),
    u(&["week", "weeks"], "weeks", T, "604800"),
    // data (decimal and binary prefixes)
    u(&["B", "byte", "bytes"], "B", D, "1"),
    u(&["kB", "KB"], "kB", D, "1000"),
    u(&["MB"], "MB", D, "1000000"),
    u(&["GB"], "GB", D, "1000000000"),
    u(&["TB"], "TB", D, "1000000000000"),
    u(&["KiB"], "KiB", D, "1024"),
    u(&["MiB"], "MiB", D, "1048576"),
    u(&["GiB"], "GiB", D, "1073741824"),
    u(&["TiB"], "TiB", D, "1099511627776"),
    u(&["bit", "bits"], "bit", D, "0.125"),
    u(&["kbit"], "kbit", D, "125"),
    u(&["Mbit"], "Mbit", D, "125000"),
    u(&["Gbit"], "Gbit", D, "125000000"),
    u(&["Mbps"], "Mbps", RATE, "125000"),
    // speed
    u(&["mph"], "mph", SPEED, "0.44704"),
    UnitDef {
        names: &["kn", "knot", "knots"],
        symbol: "kn",
        dims: SPEED,
        num: "1852",
        den: "3600",
        offset: "0",
    },
    UnitDef {
        names: &["kmh", "kph"],
        symbol: "km/h",
        dims: SPEED,
        num: "1000",
        den: "3600",
        offset: "0",
    },
    // temperature (conversion only)
    u(&["K", "kelvin"], "K", K, "1"),
    UnitDef {
        names: &["degC", "°C", "celsius"],
        symbol: "°C",
        dims: K,
        num: "1",
        den: "1",
        offset: "273.15",
    },
    UnitDef {
        names: &["degF", "°F", "fahrenheit"],
        symbol: "°F",
        dims: K,
        num: "5",
        den: "9",
        offset: "459.67",
    },
];

/// ISO 4217 codes calq accepts as currency units.
pub static CURRENCIES: &[&str] = &[
    "UAH", "USD", "EUR", "GBP", "PLN", "CHF", "CZK", "HUF", "RON", "BGN", "DKK", "NOK", "SEK",
    "ISK", "TRY", "GEL", "MDL", "KZT", "AZN", "AMD", "UZS", "JPY", "CNY", "HKD", "SGD", "KRW",
    "INR", "IDR", "THB", "MYR", "PHP", "VND", "AUD", "NZD", "CAD", "MXN", "BRL", "ARS", "CLP",
    "COP", "PEN", "ZAR", "EGP", "ILS", "AED", "SAR", "QAR", "KWD", "BHD", "OMR", "JOD", "TND",
    "MAD", "NGN", "RSD", "BYN", "LBP", "DZD", "BDT", "PKR", "LKR", "TWD",
];

/// Digits after the decimal point in the currency's minor unit.
pub fn minor_digits(code: &str) -> u32 {
    match code {
        "JPY" | "KRW" | "VND" | "CLP" | "ISK" | "UZS" | "IDR" => 0,
        "KWD" | "BHD" | "OMR" | "JOD" | "TND" => 3,
        _ => 2,
    }
}

/// Calendar units: valid on dates, but with no fixed length in seconds.
pub const CALENDAR_UNITS: &[&str] = &["month", "months", "year", "years"];

fn dec(s: &str) -> Decimal {
    Decimal::from_str_exact(s).expect("unit table holds valid decimals")
}

pub fn lookup(name: &str) -> Option<&'static UnitDef> {
    UNITS.iter().find(|d| d.names.contains(&name))
}

pub fn is_currency(name: &str) -> bool {
    CURRENCIES.contains(&name)
}

/// `usd` -> `USD` when the name is not a unit but its upper case is a currency code;
/// each rewrite is recorded as an assumption.
pub fn normalize_currencies(u: &UnitExpr, notes: &mut Notes) -> UnitExpr {
    UnitExpr(
        u.0.iter()
            .map(|(n, e)| {
                note_ambiguous(n, notes);
                let up = n.to_ascii_uppercase();
                if *n != up && lookup(n).is_none() && is_currency(&up) {
                    notes.assume(format!("read '{n}' as the currency code {up}"));
                    (up, *e)
                } else {
                    (n.clone(), *e)
                }
            })
            .collect(),
    )
}

/// States the reading of unit names that mean different things in different places.
fn note_ambiguous(n: &str, notes: &mut Notes) {
    match n {
        "gal" | "gallon" | "gallons" => {
            notes.assume("gal is the US gallon (3.785411784 l); the imperial gallon is 4.54609 l")
        }
        "kB" | "KB" => notes.assume("kB is 1000 bytes; for 1024 bytes use KiB"),
        _ => {}
    }
}

pub fn all_names() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = UNITS.iter().flat_map(|d| d.names.iter().copied()).collect();
    v.extend(CURRENCIES.iter().copied());
    v.extend(CALENDAR_UNITS.iter().copied());
    v
}

/// What one unit name means.
enum Resolved {
    Unit(&'static UnitDef),
    Currency(String),
}

fn resolve(name: &str) -> Result<Resolved> {
    if let Some(d) = lookup(name) {
        return Ok(Resolved::Unit(d));
    }
    if is_currency(name) {
        return Ok(Resolved::Currency(name.to_string()));
    }
    if CALENDAR_UNITS.contains(&name) {
        return Err(CalqError::new(format!("'{name}' has no fixed length"))
            .hint("months and years only work on dates: 2026-01-31 + 1 month; for an average use days"));
    }
    let low = name.to_lowercase();
    if low.starts_with("workday") || low.starts_with("businessday") || low == "bd" {
        return Err(CalqError::new(format!(
            "'{name}' is not a unit: working days depend on the calendar"
        ))
        .hint("use add_workdays(UA, 2026-12-15, 5) or workdays(UA, 2026-12-01..2026-12-31)"));
    }
    Err(CalqError::new(format!("unknown unit '{name}'"))
        .hint("call explain units for the list")
        .suggest(did_you_mean(name, &all_names())))
}

/// An exact rational factor to base units: base = value * num / den.
#[derive(Debug, Clone, Copy)]
pub struct Factor {
    pub num: Decimal,
    pub den: Decimal,
}

/// The factor (to base units) and dimensions of a whole unit expression.
pub fn factor_of(u: &UnitExpr) -> Result<(Factor, Dims)> {
    let mut f = Factor {
        num: Decimal::ONE,
        den: Decimal::ONE,
    };
    let mut dims = Dims::none();
    for (name, exp) in &u.0 {
        let (n, d, dm) = match resolve(name)? {
            Resolved::Unit(def) => {
                if def.dims == K && (u.0.len() > 1 || *exp != 1) {
                    return Err(temperature_error());
                }
                (
                    dec(def.num),
                    dec(def.den),
                    Dims {
                        base: def.dims,
                        cur: Default::default(),
                    },
                )
            }
            Resolved::Currency(code) => (Decimal::ONE, Decimal::ONE, Dims::currency(&code)),
        };
        let e = i8::try_from(*exp).map_err(|_| CalqError::new("unit exponent too large"))?;
        let mut scratch = Notes::default();
        let (pn, pd) = (
            num::pow_int(n, i64::from(e.abs()), &mut scratch)?,
            num::pow_int(d, i64::from(e.abs()), &mut scratch)?,
        );
        if e >= 0 {
            f = Factor {
                num: num::mul(f.num, pn)?,
                den: num::mul(f.den, pd)?,
            };
        } else {
            f = Factor {
                num: num::mul(f.num, pd)?,
                den: num::mul(f.den, pn)?,
            };
        }
        dims = dims.combine(&dm.pow(e), 1);
    }
    Ok((f, dims))
}

fn temperature_def(u: &UnitExpr) -> Option<&'static UnitDef> {
    match u.0.as_slice() {
        [(name, 1)] => lookup(name).filter(|d| d.dims == K),
        _ => None,
    }
}

fn temperature_error() -> CalqError {
    CalqError::new("calq converts temperatures but does not do arithmetic with them")
        .hint("convert instead: 72 degF -> degC; for a difference, compute it in K")
}

/// A number with a unit as written. The value stays in that unit, so `150 km / 2 h`
/// is exactly `75 km/h`; scaling happens once, when converting.
pub fn quantity(n: Decimal, u: &UnitExpr) -> Result<Quantity> {
    let (_, dims) = factor_of(u)?;
    Ok(Quantity {
        value: n,
        dims,
        display: Some(u.clone()),
    })
}

fn display_or_base(q: &Quantity) -> UnitExpr {
    q.display.clone().unwrap_or_else(|| base_display(&q.dims))
}

/// `v` in unit `from`, expressed in unit `to` (same dimensions): one division at the end.
pub fn rescale(v: Decimal, from: &UnitExpr, to: &UnitExpr, notes: &mut Notes) -> Result<Decimal> {
    if let (Some(a), Some(b)) = (temperature_def(from), temperature_def(to)) {
        // v_to = (v + off_a) * na * db / (da * nb) - off_b
        let top = num::mul(
            num::mul(num::add(v, dec(a.offset))?, dec(a.num))?,
            dec(b.den),
        )?;
        let bottom = num::mul(dec(a.den), dec(b.num))?;
        return num::sub(num::div_exact(top, bottom, notes)?, dec(b.offset));
    }
    let (ff, _) = factor_of(from)?;
    let (tf, _) = factor_of(to)?;
    let top = num::mul(num::mul(v, ff.num)?, tf.den)?;
    let bottom = num::mul(ff.den, tf.num)?;
    if top == num::mul(v, bottom)? {
        return Ok(v);
    }
    num::div_exact(top, bottom, notes)
}

/// The value of `q` expressed in unit `u` (which must have the same dimensions).
pub fn value_in(q: &Quantity, u: &UnitExpr, notes: &mut Notes) -> Result<Decimal> {
    rescale(q.value, &display_or_base(q), u, notes)
}

pub fn convert_to(q: &Quantity, target: &UnitExpr, notes: &mut Notes) -> Result<Quantity> {
    let (_, dims) = factor_of(target)?;
    if dims != q.dims {
        return Err(CalqError::new(format!(
            "cannot convert {} to {}",
            q.dims.describe(),
            dims.describe()
        ))
        .hint("the target unit must measure the same thing"));
    }
    let from = display_or_base(q);
    warn_decimal_data(Some(&from), Some(target), &q.dims, notes);
    let value = rescale(q.value, &from, target, notes)?;
    Ok(Quantity {
        value,
        dims: q.dims.clone(),
        display: Some(target.clone()),
    })
}

/// Text for a unit expression: `UAH/kg`, `m^2`, `km/h`.
pub fn unit_string(u: &UnitExpr) -> String {
    let sym = |n: &str| {
        lookup(n)
            .map(|d| d.symbol.to_string())
            .unwrap_or_else(|| n.to_string())
    };
    let part = |n: &str, e: i32| {
        if e == 1 {
            sym(n)
        } else {
            format!("{}^{e}", sym(n))
        }
    };
    let num: Vec<String> =
        u.0.iter()
            .filter(|(_, e)| *e > 0)
            .map(|(n, e)| part(n, *e))
            .collect();
    let den: Vec<String> =
        u.0.iter()
            .filter(|(_, e)| *e < 0)
            .map(|(n, e)| part(n, -e))
            .collect();
    let top = if num.is_empty() {
        "1".to_string()
    } else {
        num.join("*")
    };
    if den.is_empty() {
        top
    } else {
        format!("{top}/{}", den.join("/"))
    }
}

/// Base-unit display for dimensions with no unit given.
pub fn base_display(dims: &Dims) -> UnitExpr {
    let names = ["m", "kg", "s", "K", "B"];
    let mut parts: Vec<(String, i32)> = Vec::new();
    for (i, e) in dims.base.iter().enumerate() {
        if *e != 0 {
            parts.push((names[i].to_string(), i32::from(*e)));
        }
    }
    for (code, e) in &dims.cur {
        parts.push((code.clone(), i32::from(*e)));
    }
    UnitExpr(parts)
}

/// The single base dimension of a plain unit (km → length), if it has exactly one.
fn single_dim(name: &str) -> Option<usize> {
    let def = lookup(name)?;
    if def.dims == K {
        return None;
    }
    let nonzero: Vec<usize> = (0..5).filter(|i| def.dims[*i] != 0).collect();
    match nonzero.as_slice() {
        [i] if def.dims[*i] == 1 => Some(*i),
        _ => None,
    }
}

/// Multiply or divide two unit expressions, cancelling units and folding units of the
/// same dimension into the first one (`GB*s/MB` → `s`, scaling `value` to match).
fn merge_units(
    x: &UnitExpr,
    y: &UnitExpr,
    sign: i32,
    value: &mut Decimal,
    notes: &mut Notes,
) -> Result<UnitExpr> {
    let mut parts: Vec<(String, i32)> = x.0.clone();
    for (n, e) in &y.0 {
        match parts.iter_mut().find(|(pn, _)| pn == n) {
            Some(p) => p.1 += sign * e,
            None => parts.push((n.clone(), sign * e)),
        }
    }
    let mut i = 0;
    while i < parts.len() {
        let mut j = i + 1;
        while j < parts.len() {
            let same = single_dim(&parts[i].0).is_some()
                && single_dim(&parts[i].0) == single_dim(&parts[j].0);
            if same && parts[i].1 != 0 {
                // value * (unit_j)^ej = value * (f_j/f_i)^ej * (unit_i)^ej
                let ej = parts[j].1;
                let from = UnitExpr(vec![(parts[j].0.clone(), ej)]);
                let to = UnitExpr(vec![(parts[i].0.clone(), ej)]);
                *value = rescale(*value, &from, &to, notes)?;
                parts[i].1 += ej;
                parts.remove(j);
            } else {
                j += 1;
            }
        }
        i += 1;
    }
    parts.retain(|(_, e)| *e != 0);
    Ok(UnitExpr(parts))
}

const DECIMAL_DATA: &[&str] = &["kB", "KB", "MB", "GB", "TB", "kbit", "Mbit", "Gbit", "Mbps"];

fn warn_decimal_data(a: Option<&UnitExpr>, b: Option<&UnitExpr>, dims: &Dims, notes: &mut Notes) {
    let units: Vec<&UnitExpr> = [a, b].into_iter().flatten().collect();
    let uses_decimal = units
        .iter()
        .any(|u| u.0.iter().any(|(n, _)| DECIMAL_DATA.contains(&n.as_str())));
    let touches_time = dims.base[2] != 0
        || units.iter().any(|u| {
            u.0.iter()
                .any(|(n, _)| lookup(n).is_some_and(|d| d.dims[2] != 0))
        });
    if uses_decimal && touches_time {
        notes.warn("GB/MB are decimal (10^9/10^6 bytes); use GiB/MiB for binary");
    }
}

pub fn arith(op: BinOp, x: &Quantity, y: &Quantity, notes: &mut Notes) -> Result<Quantity> {
    if x.dims.base[3] != 0 || y.dims.base[3] != 0 {
        return Err(temperature_error());
    }
    match op {
        BinOp::Add | BinOp::Sub => {
            if x.dims != y.dims {
                let mut e = CalqError::new(format!(
                    "cannot add {} and {}",
                    x.dims.describe(),
                    y.dims.describe()
                ));
                if let Some((a, b)) = x.dims.money_code().zip(y.dims.money_code()) {
                    e = CalqError::new(format!("cannot add {a} and {b}: convert first"))
                        .hint(format!("convert first: (5 {b} -> {a}) + 100 {a}"));
                }
                return Err(e);
            }
            let (value_y, display) = match (&x.display, &y.display) {
                (Some(dx), Some(dy)) if dx != dy => {
                    (rescale(y.value, dy, dx, notes)?, x.display.clone())
                }
                (None, Some(_)) => (y.value, y.display.clone()),
                _ => (y.value, x.display.clone()),
            };
            let value = if op == BinOp::Add {
                num::add(x.value, value_y)?
            } else {
                num::sub(x.value, value_y)?
            };
            Ok(Quantity {
                value,
                dims: x.dims.clone(),
                display,
            })
        }
        BinOp::Mul | BinOp::Div => {
            // An angle times a length is an arc length: the angle goes in as radians,
            // a plain number (30 deg × 2 m = 1.047 m, as θ·r).
            let as_radians =
                |q: &Quantity, other: &Quantity, notes: &mut Notes| -> Result<Option<Quantity>> {
                    match &q.display {
                        Some(u) if crate::math::is_angle(u) && !other.dims.is_none() => Ok(Some(
                            Quantity::number(rescale(q.value, u, &UnitExpr(vec![]), notes)?),
                        )),
                        _ => Ok(None),
                    }
                };
            if let Some(xr) = as_radians(x, y, notes)? {
                return arith(op, &xr, y, notes);
            }
            if let Some(yr) = as_radians(y, x, notes)? {
                return arith(op, x, &yr, notes);
            }
            let sign = if op == BinOp::Mul { 1 } else { -1 };
            let mut value = if op == BinOp::Mul {
                num::mul(x.value, y.value)?
            } else {
                num::div_exact(x.value, y.value, notes)?
            };
            let dims = x.dims.combine(&y.dims, sign as i8);
            if dims.max_exponent() > 20 {
                return Err(CalqError::new("unit exponent too large (at most 20)"));
            }
            warn_decimal_data(x.display.as_ref(), y.display.as_ref(), &dims, notes);
            let dx = display_or_base(x);
            let dy = display_or_base(y);
            let mut merged = merge_units(&dx, &dy, sign, &mut value, notes)?;
            // A plain number or pure money is shown without units, so leftover
            // units of one dimension written differently (gal/l, mph/km*h) must
            // be folded into the value: 55 UAH/l * 5 gal is 1040.99 UAH.
            let canonical = if dims.is_none() {
                Some(UnitExpr(vec![]))
            } else {
                dims.money_code()
                    .map(|c| UnitExpr(vec![(c.to_string(), 1)]))
            };
            if let Some(c) = canonical {
                if merged != c {
                    value = rescale(value, &merged, &c, notes)?;
                    merged = c;
                }
            }
            let display = if merged.0.is_empty() {
                None
            } else {
                Some(merged)
            };
            Ok(Quantity {
                value,
                dims,
                display,
            })
        }
        BinOp::Pow => {
            if !y.dims.is_none() {
                return Err(CalqError::new("an exponent must be a plain number"));
            }
            let e = num::to_int(y.value).ok_or_else(|| {
                CalqError::new("only whole-number exponents are supported")
                    .hint("calq has no roots or fractional powers")
            })?;
            let value = num::pow_int(x.value, e, notes)?;
            if x.dims.is_none() {
                return Ok(Quantity::number(value));
            }
            let n = i8::try_from(e).map_err(|_| CalqError::new("exponent too large for a unit"))?;
            if x.dims.pow(n).max_exponent() > 20 {
                return Err(CalqError::new("unit exponent too large (at most 20)"));
            }
            let display = x.display.clone().map(|d| {
                UnitExpr(
                    d.0.into_iter()
                        .map(|(name, ex)| (name, ex * i32::from(n)))
                        .collect(),
                )
            });
            Ok(Quantity {
                value,
                dims: x.dims.pow(n),
                display,
            })
        }
    }
}
