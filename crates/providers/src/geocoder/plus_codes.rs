//! Open Location Codes with ten digits, as `com.google.openlocationcode` makes them.

use fleet_core::java;

const ALPHABET: &[u8; 20] = b"23456789CFGHJMPQRVWX";
/// Steps of 1/8000 of a degree, the size of the last pair of digits.
const STEPS_PER_DEGREE: i64 = 8000;
/// The Java library first cuts off at these finer grids, which decides values that sit on a border.
const LATITUDE_PRECISION: i64 = STEPS_PER_DEGREE * 3125;
const LONGITUDE_PRECISION: i64 = STEPS_PER_DEGREE * 1024;

pub fn encode(latitude: f64, longitude: f64) -> String {
    // The rounding at the sixth decimal hides noise from the multiplication.
    let steps = |value: f64, precision: i64| (java::round(value * precision as f64 * 1e6) as f64 / 1e6) as i64;
    let latitude = steps(latitude.clamp(-90.0, 90.0) + 90.0, LATITUDE_PRECISION).min(180 * LATITUDE_PRECISION - 1);
    let longitude = steps(longitude + 180.0, LONGITUDE_PRECISION).rem_euclid(360 * LONGITUDE_PRECISION);

    let mut latitude = latitude / (LATITUDE_PRECISION / STEPS_PER_DEGREE);
    let mut longitude = longitude / (LONGITUDE_PRECISION / STEPS_PER_DEGREE);
    let mut code = [0u8; 10];
    for pair in code.chunks_exact_mut(2).rev() {
        pair[0] = ALPHABET[(latitude % 20) as usize];
        pair[1] = ALPHABET[(longitude % 20) as usize];
        latitude /= 20;
        longitude /= 20;
    }
    let code: String = code.into_iter().map(char::from).collect();
    format!("{}+{}", &code[..8], &code[8..])
}
