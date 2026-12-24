//! Calendars and geofences come from users, so no text may panic or take long.

use std::time::{Duration, Instant};

use fleet_core::date::Date;
use fleet_processing::geofence::Geometry;
use fleet_processing::model::Calendar;

/// xorshift, so that a failure can be repeated.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit.max(1) as u64) as usize
    }

    /// Removes, replaces, repeats or cuts off a few characters.
    fn damage(&mut self, text: &str) -> String {
        const SYMBOLS: &str = "0123456789:;=,-+TZ()\r\n .eEż😀\0";
        let mut chars: Vec<char> = text.chars().collect();
        for _ in 0..=self.below(4) {
            let at = self.below(chars.len() + 1);
            let symbol = SYMBOLS.chars().nth(self.below(SYMBOLS.chars().count())).unwrap();
            match self.below(5) {
                0 if at < chars.len() => drop(chars.remove(at)),
                1 => chars.insert(at, symbol),
                2 => chars.truncate(at),
                3 => {
                    let end = (at + self.below(30)).min(chars.len());
                    let copy: Vec<char> = chars[at..end].to_vec();
                    chars.splice(at..at, copy);
                }
                _ if at < chars.len() => chars[at] = symbol,
                _ => {}
            }
        }
        chars.into_iter().collect()
    }
}

#[test]
fn damaged_calendars() {
    let texts: Vec<String> = include_str!("vectors/calendars.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()["text"].as_str().unwrap().to_owned())
        .collect();
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    for _ in 0..5000 {
        let index = random.below(texts.len());
        let text = random.damage(&texts[index]);
        let start = Instant::now();
        let calendar = Calendar { data: text.clone().into_bytes(), ..Default::default() };
        let _ = calendar.check_moment(Date::new(1_704_110_400_000));
        assert!(start.elapsed() < Duration::from_secs(5), "too slow: {text}");
    }
}

#[test]
fn damaged_geofences() {
    let texts = [
        "CIRCLE (55.75414 37.6204, 100)",
        "POLYGON ((55.75474 37.61823, 55.75513 37.61888, 55.7535 37.6222, 55.75315 37.62165))",
        "LINESTRING (56.836 60.6126, 56.8393 60.6114, 56.83887 60.60811)",
    ];
    let mut random = Random(0x1234_5678_9ABC_DEF1);
    for _ in 0..20_000 {
        let index = random.below(texts.len());
        let text = random.damage(texts[index]);
        if let Ok(geometry) = Geometry::parse(&text, 25.0) {
            geometry.contains_point(55.754, 37.6204);
            geometry.intersects_segment(55.0, 37.0, 56.0, 38.0);
            geometry.area();
            geometry.to_wkt();
        }
    }
}
