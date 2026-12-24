// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! China's GCJ-02 datum, which Chinese map services expect instead of WGS-84.

use std::f64::consts::PI;

const RADIUS: f64 = 6378245.0;
const CORRECTION: f64 = 0.006_693_421_622_965_943;

pub fn wgs84_to_gcj02(latitude: f64, longitude: f64) -> (f64, f64) {
    let (y, x) = (latitude - 35.0, longitude - 105.0);
    let sine = (latitude / 180.0 * PI).sin();
    let magic = 1.0 - CORRECTION * sine * sine;
    let root = magic.sqrt();
    let latitude_offset = (latitude_shift(y, x) * 180.0) / ((RADIUS * (1.0 - CORRECTION)) / (magic * root) * PI);
    let longitude_offset = (longitude_shift(y, x) * 180.0) / (RADIUS / root * (latitude / 180.0 * PI).cos() * PI);
    (latitude + latitude_offset, longitude + longitude_offset)
}

fn waves(value: f64, terms: [(f64, f64); 2]) -> f64 {
    terms.into_iter().map(|(size, scale)| size * (value * scale * PI).sin()).sum::<f64>() * 2.0 / 3.0
}

fn longitude_shift(y: f64, x: f64) -> f64 {
    300.0
        + x
        + 2.0 * y
        + 0.1 * x * x
        + 0.1 * x * y
        + 0.1 * x.abs().sqrt()
        + waves(x, [(20.0, 6.0), (20.0, 2.0)])
        + waves(x, [(20.0, 1.0), (40.0, 1.0 / 3.0)])
        + waves(x, [(150.0, 1.0 / 12.0), (300.0, 1.0 / 30.0)])
}

fn latitude_shift(y: f64, x: f64) -> f64 {
    -100.0
        + 2.0 * x
        + 3.0 * y
        + 0.2 * y * y
        + 0.1 * x * y
        + 0.2 * x.abs().sqrt()
        + waves(x, [(20.0, 6.0), (20.0, 2.0)])
        + waves(y, [(20.0, 1.0), (40.0, 1.0 / 3.0)])
        + waves(y, [(160.0, 1.0 / 12.0), (320.0, 1.0 / 30.0)])
}
