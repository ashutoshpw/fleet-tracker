//! Methods of `java.lang.Math`, in expressions called as `math:name(...)`.

use super::overload::Method;
use super::values::*;
use crate::error::{Result, fail};
use crate::object::Object;

/// Java's `Math.max` and `min`: NaN wins, and `-0.0` is below `0.0`.
pub fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a.total_cmp(&b).is_ge() {
        a
    } else {
        b
    }
}

pub fn min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a.total_cmp(&b).is_le() {
        a
    } else {
        b
    }
}

fn exact<T: Into<Object>>(value: Option<T>) -> Result<Object> {
    match value {
        Some(value) => Ok(value.into()),
        None => fail!("ArithmeticException: overflow"),
    }
}

fn nonzero(value: i64) -> Result<i64> {
    if value == 0 { fail!("ArithmeticException: / by zero") } else { Ok(value) }
}

fn floor_div(a: i64, b: i64) -> Result<i64> {
    let b = nonzero(b)?;
    let quotient = a.wrapping_div(b);
    Ok(if (a % b != 0) && ((a < 0) != (b < 0)) { quotient - 1 } else { quotient })
}

fn floor_mod(a: i64, b: i64) -> Result<i64> {
    let remainder = a.wrapping_rem(nonzero(b)?);
    Ok(if remainder != 0 && ((remainder < 0) != (b < 0)) { remainder + b } else { remainder })
}

fn clamp(value: i64, low: i64, high: i64) -> Result<i64> {
    if low > high {
        fail!("IllegalArgumentException: {low} > {high}");
    }
    Ok(value.clamp(low, high))
}

fn clamp_double(value: f64, low: f64, high: f64) -> Result<f64> {
    if low.is_nan() || high.is_nan() || low.total_cmp(&high).is_gt() {
        fail!("IllegalArgumentException: {low} > {high}");
    }
    Ok(min(high, max(value, low)))
}

fn ieee_remainder(value: f64, divisor: f64) -> f64 {
    if divisor.is_infinite() && value.is_finite() {
        return value;
    }
    let remainder = value % divisor;
    let (size, half) = (remainder.abs(), divisor.abs() / 2.0);
    // A tie goes to the even quotient.
    let odd = ((value.abs() - size) / divisor.abs()) % 2.0 != 0.0;
    if size > half || size == half && odd { remainder - divisor.abs().copysign(remainder) } else { remainder }
}

/// Java `Math.round`: halves go up, and the sum with a half does not round.
fn round(value: f64) -> i64 {
    let floor = value.floor();
    (if value - floor >= 0.5 { floor + 1.0 } else { floor }) as i64
}

/// Java `Math.pow`, which differs from C where a base of 1 or -1 meets NaN or infinity.
fn pow(base: f64, exponent: f64) -> f64 {
    if exponent.is_nan() && base == 1.0 || exponent.is_infinite() && base.abs() == 1.0 {
        return f64::NAN;
    }
    base.powf(exponent)
}

fn signum(value: f64) -> f64 {
    if value == 0.0 || value.is_nan() { value } else { value.signum() }
}

/// `Math.random()` cannot give reproducible results anyway, so the clock is good enough as a source.
fn random() -> f64 {
    use std::hash::{BuildHasher, RandomState};
    (RandomState::new().hash_one(0) >> 11) as f64 / (1u64 << 53) as f64
}

pub const MATH: &[Method] = &[
    ("abs", "I", |_, a| Ok(int(&a[0]).wrapping_abs().into())),
    ("abs", "J", |_, a| Ok(long(&a[0]).wrapping_abs().into())),
    ("abs", "F", |_, a| Ok(float(&a[0]).abs().into())),
    ("abs", "D", |_, a| Ok(double(&a[0]).abs().into())),
    ("absExact", "I", |_, a| exact(int(&a[0]).checked_abs())),
    ("absExact", "J", |_, a| exact(long(&a[0]).checked_abs())),
    ("max", "II", |_, a| Ok(int(&a[0]).max(int(&a[1])).into())),
    ("max", "JJ", |_, a| Ok(long(&a[0]).max(long(&a[1])).into())),
    ("max", "FF", |_, a| Ok((max(double(&a[0]), double(&a[1])) as f32).into())),
    ("max", "DD", |_, a| Ok(max(double(&a[0]), double(&a[1])).into())),
    ("min", "II", |_, a| Ok(int(&a[0]).min(int(&a[1])).into())),
    ("min", "JJ", |_, a| Ok(long(&a[0]).min(long(&a[1])).into())),
    ("min", "FF", |_, a| Ok((min(double(&a[0]), double(&a[1])) as f32).into())),
    ("min", "DD", |_, a| Ok(min(double(&a[0]), double(&a[1])).into())),
    ("round", "F", |_, a| Ok((round(double(&a[0])).clamp(i32::MIN.into(), i32::MAX.into()) as i32).into())),
    ("round", "D", |_, a| Ok(round(double(&a[0])).into())),
    ("rint", "D", |_, a| Ok(double(&a[0]).round_ties_even().into())),
    ("floor", "D", |_, a| Ok(double(&a[0]).floor().into())),
    ("ceil", "D", |_, a| Ok(double(&a[0]).ceil().into())),
    ("signum", "F", |_, a| Ok((signum(double(&a[0])) as f32).into())),
    ("signum", "D", |_, a| Ok(signum(double(&a[0])).into())),
    ("copySign", "FF", |_, a| Ok(float(&a[0]).copysign(float(&a[1])).into())),
    ("copySign", "DD", |_, a| Ok(double(&a[0]).copysign(double(&a[1])).into())),
    ("sqrt", "D", |_, a| Ok(double(&a[0]).sqrt().into())),
    ("cbrt", "D", |_, a| Ok(double(&a[0]).cbrt().into())),
    ("pow", "DD", |_, a| Ok(pow(double(&a[0]), double(&a[1])).into())),
    ("exp", "D", |_, a| Ok(double(&a[0]).exp().into())),
    ("expm1", "D", |_, a| Ok(double(&a[0]).exp_m1().into())),
    ("log", "D", |_, a| Ok(double(&a[0]).ln().into())),
    ("log10", "D", |_, a| Ok(double(&a[0]).log10().into())),
    ("log1p", "D", |_, a| Ok(double(&a[0]).ln_1p().into())),
    ("sin", "D", |_, a| Ok(double(&a[0]).sin().into())),
    ("cos", "D", |_, a| Ok(double(&a[0]).cos().into())),
    ("tan", "D", |_, a| Ok(double(&a[0]).tan().into())),
    ("asin", "D", |_, a| Ok(double(&a[0]).asin().into())),
    ("acos", "D", |_, a| Ok(double(&a[0]).acos().into())),
    ("atan", "D", |_, a| Ok(double(&a[0]).atan().into())),
    ("atan2", "DD", |_, a| Ok(double(&a[0]).atan2(double(&a[1])).into())),
    ("sinh", "D", |_, a| Ok(double(&a[0]).sinh().into())),
    ("cosh", "D", |_, a| Ok(double(&a[0]).cosh().into())),
    ("tanh", "D", |_, a| Ok(double(&a[0]).tanh().into())),
    ("hypot", "DD", |_, a| Ok(double(&a[0]).hypot(double(&a[1])).into())),
    ("toRadians", "D", |_, a| Ok((double(&a[0]) * (std::f64::consts::PI / 180.0)).into())),
    ("toDegrees", "D", |_, a| Ok((double(&a[0]) * (180.0 / std::f64::consts::PI)).into())),
    ("fma", "FFF", |_, a| Ok(float(&a[0]).mul_add(float(&a[1]), float(&a[2])).into())),
    ("fma", "DDD", |_, a| Ok(double(&a[0]).mul_add(double(&a[1]), double(&a[2])).into())),
    ("clamp", "JII", |_, a| Ok((clamp(long(&a[0]), long(&a[1]), long(&a[2]))? as i32).into())),
    ("clamp", "JJJ", |_, a| Ok(clamp(long(&a[0]), long(&a[1]), long(&a[2]))?.into())),
    ("clamp", "DDD", |_, a| Ok(clamp_double(double(&a[0]), double(&a[1]), double(&a[2]))?.into())),
    ("clamp", "FFF", |_, a| Ok((clamp_double(double(&a[0]), double(&a[1]), double(&a[2]))? as f32).into())),
    ("nextUp", "D", |_, a| Ok(double(&a[0]).next_up().into())),
    ("nextUp", "F", |_, a| Ok(float(&a[0]).next_up().into())),
    ("nextDown", "D", |_, a| Ok(double(&a[0]).next_down().into())),
    ("nextDown", "F", |_, a| Ok(float(&a[0]).next_down().into())),
    ("ulp", "D", |_, a| Ok((double(&a[0]).abs().next_up() - double(&a[0]).abs()).into())),
    ("ulp", "F", |_, a| Ok((float(&a[0]).abs().next_up() - float(&a[0]).abs()).into())),
    ("IEEEremainder", "DD", |_, a| Ok(ieee_remainder(double(&a[0]), double(&a[1])).into())),
    ("divideExact", "II", |_, a| exact(int(&a[0]).checked_div(nonzero(long(&a[1]))? as i32))),
    ("divideExact", "JJ", |_, a| exact(long(&a[0]).checked_div(nonzero(long(&a[1]))?))),
    ("ceilDiv", "II", |_, a| Ok((floor_div(-long(&a[0]), long(&a[1]))?.wrapping_neg() as i32).into())),
    ("ceilMod", "II", |_, a| Ok((-floor_mod(-long(&a[0]), long(&a[1]))? as i32).into())),
    ("multiplyFull", "II", |_, a| Ok((long(&a[0]) * long(&a[1])).into())),
    ("random", "", |_, _| Ok(random().into())),
    ("floorDiv", "II", |_, a| Ok((floor_div(long(&a[0]), long(&a[1]))? as i32).into())),
    ("floorDiv", "JI", |_, a| Ok(floor_div(long(&a[0]), long(&a[1]))?.into())),
    ("floorDiv", "JJ", |_, a| Ok(floor_div(long(&a[0]), long(&a[1]))?.into())),
    ("floorMod", "II", |_, a| Ok((floor_mod(long(&a[0]), long(&a[1]))? as i32).into())),
    ("floorMod", "JI", |_, a| Ok((floor_mod(long(&a[0]), long(&a[1]))? as i32).into())),
    ("floorMod", "JJ", |_, a| Ok(floor_mod(long(&a[0]), long(&a[1]))?.into())),
    ("addExact", "II", |_, a| exact(int(&a[0]).checked_add(int(&a[1])))),
    ("addExact", "JJ", |_, a| exact(long(&a[0]).checked_add(long(&a[1])))),
    ("subtractExact", "II", |_, a| exact(int(&a[0]).checked_sub(int(&a[1])))),
    ("subtractExact", "JJ", |_, a| exact(long(&a[0]).checked_sub(long(&a[1])))),
    ("multiplyExact", "II", |_, a| exact(int(&a[0]).checked_mul(int(&a[1])))),
    ("multiplyExact", "JI", |_, a| exact(long(&a[0]).checked_mul(long(&a[1])))),
    ("multiplyExact", "JJ", |_, a| exact(long(&a[0]).checked_mul(long(&a[1])))),
    ("incrementExact", "I", |_, a| exact(int(&a[0]).checked_add(1))),
    ("incrementExact", "J", |_, a| exact(long(&a[0]).checked_add(1))),
    ("decrementExact", "I", |_, a| exact(int(&a[0]).checked_sub(1))),
    ("decrementExact", "J", |_, a| exact(long(&a[0]).checked_sub(1))),
    ("negateExact", "I", |_, a| exact(int(&a[0]).checked_neg())),
    ("negateExact", "J", |_, a| exact(long(&a[0]).checked_neg())),
    ("toIntExact", "J", |_, a| exact(i32::try_from(long(&a[0])).ok())),
];
