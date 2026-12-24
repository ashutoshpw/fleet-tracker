//! Compares schedules with what Traccar's own `Calendar` class answered. `tests/vectors/README.md` says how.

use fleet_core::date::Date;
use fleet_processing::model::Calendar;
use serde_json::Value;

#[test]
fn schedules_match_traccar() {
    let mut failures = Vec::new();
    let mut checks = 0;
    for line in include_str!("vectors/calendars.jsonl").lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        let text = case["text"].as_str().unwrap();
        let calendar = Calendar { data: text.as_bytes().to_vec(), ..Default::default() };
        let Some(expected) = case["checks"].as_array() else {
            if calendar.schedule().is_ok() {
                failures.push(format!("{text}\nmust not parse"));
            }
            continue;
        };
        for check in expected {
            checks += 1;
            let date = Date::from_seconds(check[0].as_i64().unwrap());
            let periods = calendar.schedule().and_then(|schedule| schedule.find_periods(date));
            let actual = periods.as_ref().ok().map(|periods| {
                periods.iter().map(|p| [p.start.millis() / 1000, p.end.millis() / 1000]).collect::<Vec<_>>()
            });
            if serde_json::to_value(&actual).unwrap() != check[1] {
                failures.push(format!("{text}\nat {date}: expected {}, got {periods:?}", check[1]));
            }
        }
    }
    assert!(checks > 5000);
    assert!(
        failures.is_empty(),
        "{} of {checks} differ:\n{}",
        failures.len(),
        failures[..failures.len().min(5)].join("\n\n")
    );
}
