//! `java.math.BigDecimal` with 34 digits of precision, for literals such as `1.5b`.

use std::cmp::Ordering;
use std::fmt;

use num_bigint::{BigInt, Sign};

use crate::error::{Result, fail};

/// Digits kept by an operation (`MathContext.DECIMAL128`, which rounds halves to even).
const PRECISION: i64 = 34;
/// Refuses numbers whose alignment would need absurd amounts of memory.
const MAX_SHIFT: i64 = 1000;

/// `unscaled * 10^-scale`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decimal {
    unscaled: BigInt,
    scale: i64,
}

fn power(exponent: i64) -> Result<BigInt> {
    if !(0..=MAX_SHIFT).contains(&exponent) {
        fail!("decimal number is out of range");
    }
    Ok(BigInt::from(10).pow(exponent as u32))
}

impl Decimal {
    pub fn from_integer(value: i128) -> Self {
        Self { unscaled: value.into(), scale: 0 }
    }

    /// Java `new BigDecimal(text)`.
    pub fn parse(text: &str) -> Option<Self> {
        let (mantissa, exponent) = match text.find(['e', 'E']) {
            Some(index) => (&text[..index], text[index + 1..].parse::<i32>().ok()? as i64),
            None => (text, 0),
        };
        let unsigned = mantissa.strip_prefix(['+', '-']).unwrap_or(mantissa);
        let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        let digits = format!("{whole}{fraction}");
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let unscaled: BigInt = digits.parse().ok()?;
        let unscaled = if mantissa.starts_with('-') { -unscaled } else { unscaled };
        Some(Self { unscaled, scale: fraction.len() as i64 - exponent })
    }

    fn digits(&self) -> i64 {
        self.unscaled.magnitude().to_string().len() as i64
    }

    pub fn is_zero(&self) -> bool {
        self.unscaled.sign() == Sign::NoSign
    }

    pub fn negate(&self) -> Self {
        Self { unscaled: -&self.unscaled, scale: self.scale }
    }

    /// Rounds to 34 digits.
    pub fn round(self) -> Self {
        let extra = self.digits() - PRECISION;
        if extra <= 0 {
            return self;
        }
        let divisor = BigInt::from(10).pow(extra as u32);
        let rounded = Self { unscaled: divide_half_even(&self.unscaled, &divisor), scale: self.scale - extra };
        // 99.9 may become 100 with one digit too many.
        rounded.round()
    }

    fn align(&self, other: &Self) -> Result<(BigInt, BigInt, i64)> {
        let scale = self.scale.max(other.scale);
        let left = &self.unscaled * power(scale - self.scale)?;
        let right = &other.unscaled * power(scale - other.scale)?;
        Ok((left, right, scale))
    }

    pub fn add(&self, other: &Self) -> Result<Self> {
        let (left, right, scale) = self.align(other)?;
        Ok(Self { unscaled: left + right, scale }.round())
    }

    pub fn multiply(&self, other: &Self) -> Self {
        Self { unscaled: &self.unscaled * &other.unscaled, scale: self.scale + other.scale }.round()
    }

    /// The divisor must not be zero.
    pub fn divide(&self, other: &Self) -> Result<Self> {
        let preferred = self.scale - other.scale;
        if self.is_zero() {
            return Ok(Self { unscaled: BigInt::ZERO, scale: preferred });
        }
        // Enough digits that rounding once more cannot change the result, plus a mark for a remainder.
        let shift = (PRECISION + 3 + other.digits() - self.digits()).max(0);
        let dividend = &self.unscaled * power(shift)?;
        let (quotient, remainder) = (&dividend / &other.unscaled, &dividend % &other.unscaled);
        if remainder.sign() == Sign::NoSign {
            let mut result = Self { unscaled: quotient, scale: preferred + shift }.round();
            let ten = BigInt::from(10);
            while result.scale > preferred && (&result.unscaled % &ten).sign() == Sign::NoSign {
                result.unscaled /= &ten;
                result.scale -= 1;
            }
            return Ok(result);
        }
        let negative = (self.unscaled.sign() == Sign::Minus) != (other.unscaled.sign() == Sign::Minus);
        let marked = quotient * 10 + if negative { -1 } else { 1 };
        Ok(Self { unscaled: marked, scale: preferred + shift + 1 }.round())
    }

    /// Has the sign of the dividend. The divisor must not be zero.
    pub fn remainder(&self, other: &Self) -> Result<Self> {
        let (left, right, scale) = self.align(other)?;
        let quotient = Self { unscaled: &left / &right, scale: 0 };
        if quotient.digits() > PRECISION {
            fail!("Division impossible");
        }
        // Java keeps the scale of `dividend - quotient * divisor`, where the quotient has no trailing zeros.
        let preferred = self.scale - other.scale;
        let mut quotient = quotient;
        if quotient.is_zero() {
            quotient.scale = preferred;
        }
        let ten = BigInt::from(10);
        while quotient.scale > preferred && !quotient.is_zero() && (&quotient.unscaled % &ten).sign() == Sign::NoSign {
            quotient.unscaled /= &ten;
            quotient.scale -= 1;
        }
        let remainder = left % right;
        let target = self.scale.max(quotient.scale + other.scale).min(scale);
        Ok(Self { unscaled: remainder / power(scale - target)?, scale: target })
    }

    pub fn compare(&self, other: &Self) -> Result<Ordering> {
        let sign = |value: &Self| value.unscaled.sign();
        let order = |sign: Sign| match sign {
            Sign::Minus => -1,
            Sign::NoSign => 0,
            Sign::Plus => 1,
        };
        let signs = order(sign(self)).cmp(&order(sign(other)));
        if signs != Ordering::Equal || self.is_zero() {
            return Ok(signs);
        }
        let magnitude = (self.digits() - self.scale).cmp(&(other.digits() - other.scale));
        if magnitude != Ordering::Equal {
            return Ok(if sign(self) == Sign::Minus { magnitude.reverse() } else { magnitude });
        }
        let (left, right, _) = self.align(other)?;
        Ok(left.cmp(&right))
    }

    /// Digits without a sign, with exactly `places` after the point. Rounds halves up, as `String.format` does.
    pub fn to_plain(&self, places: usize) -> Result<String> {
        let shift = places as i64 - self.scale;
        let magnitude = BigInt::from(self.unscaled.magnitude().clone());
        let digits = if shift >= 0 {
            magnitude * power(shift)?
        } else if -shift > self.digits() + 1 {
            BigInt::ZERO
        } else {
            let divisor = power(-shift)?;
            (magnitude * 2 + &divisor) / (divisor * 2)
        };
        let padded = format!("{digits:0>width$}", width = places + 1);
        let (whole, fraction) = padded.split_at(padded.len() - places);
        Ok(if places == 0 { whole.to_owned() } else { format!("{whole}.{fraction}") })
    }

    /// Like `1.25e+03`, without a sign.
    pub fn to_scientific(&self, places: usize) -> Result<String> {
        let mut exponent = if self.is_zero() { 0 } else { self.digits() - 1 - self.scale };
        let mantissa = |exponent: i64| Self { unscaled: self.unscaled.clone(), scale: self.scale + exponent };
        let mut digits = mantissa(exponent).to_plain(places)?;
        if digits.starts_with("10") {
            exponent += 1;
            digits = mantissa(exponent).to_plain(places)?;
        }
        let sign = if exponent < 0 { '-' } else { '+' };
        Ok(format!("{digits}e{sign}{:02}", exponent.abs()))
    }

    pub fn to_f64(&self) -> f64 {
        format!("{}e{}", self.unscaled, -self.scale).parse().unwrap_or(f64::NAN)
    }

    /// Java `longValueExact()`.
    pub fn to_exact_i64(&self) -> Option<i64> {
        let whole = self.to_i64();
        (self.compare(&Self::from_integer(whole.into())).ok()? == Ordering::Equal).then_some(whole)
    }

    /// Java `longValue()`: cuts off the fraction and keeps the low 64 bits.
    pub fn to_i64(&self) -> i64 {
        let whole = if self.scale > 0 {
            match power(self.scale) {
                Ok(divisor) => &self.unscaled / divisor,
                Err(_) => BigInt::ZERO,
            }
        } else if self.scale > -64 {
            &self.unscaled * BigInt::from(10).pow(-self.scale as u32)
        } else {
            BigInt::ZERO
        };
        let low = &whole & BigInt::from(u64::MAX);
        u64::try_from(low).unwrap_or_default() as i64
    }
}

fn divide_half_even(value: &BigInt, divisor: &BigInt) -> BigInt {
    let (quotient, remainder) = (value / divisor, value % divisor);
    let twice = remainder.magnitude() * 2u32;
    let odd = quotient.bit(0);
    let away = match twice.cmp(divisor.magnitude()) {
        Ordering::Greater => true,
        Ordering::Equal => odd,
        Ordering::Less => false,
    };
    match (away, value.sign() == Sign::Minus) {
        (true, true) => quotient - 1,
        (true, false) => quotient + 1,
        (false, _) => quotient,
    }
}

/// Java `BigDecimal.toString()`.
impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits = self.unscaled.magnitude().to_string();
        if self.unscaled.sign() == Sign::Minus {
            f.write_str("-")?;
        }
        let exponent = digits.len() as i64 - 1 - self.scale;
        if self.scale == 0 {
            f.write_str(&digits)
        } else if self.scale > 0 && exponent >= -6 {
            let padded = format!("{digits:0>width$}", width = self.scale as usize + 1);
            let (whole, fraction) = padded.split_at(padded.len() - self.scale as usize);
            write!(f, "{whole}.{fraction}")
        } else {
            let (first, rest) = digits.split_at(1);
            let point = if rest.is_empty() { "" } else { "." };
            write!(f, "{first}{point}{rest}E{exponent:+}")
        }
    }
}
