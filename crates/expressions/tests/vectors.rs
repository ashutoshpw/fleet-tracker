//! Compares results with those of the real JEXL. See `vectors/README.md`.

use fleet_core::date::Date;
use fleet_core::model::Value;
use fleet_expressions::{Engine, Object, Options, Variables};

/// The same position that the generator used.
fn variables() -> Variables {
    let mut variables = Variables::default();
    for (name, value) in [
        ("adc1", Value::Int(128)),
        ("adc2", Value::Int(100)),
        ("io9", Value::Int(0)),
        ("neg", Value::Int(-7)),
        ("big", Value::Long(i64::MAX - 7)),
        ("lng", Value::Long(5)),
        ("odometer", Value::Long(123_456_789)),
        ("power", Value::Double(12.65)),
        ("battery", Value::Double(3.0)),
        ("nan", Value::Double(f64::NAN)),
        ("huge", Value::Double(1e300)),
        ("fuel", Value::Double(0.0)),
        ("ignition", Value::Bool(true)),
        ("motion", Value::Bool(false)),
        ("result", Value::String("success".into())),
        ("num", Value::String("12".into())),
        ("dec", Value::String("12.5".into())),
        ("hex", Value::String("00ff1A".into())),
        ("alarm", Value::String("sos,lowBattery".into())),
        ("sp", Value::String(" a b ".into())),
        ("yes", Value::String("true".into())),
        ("no", Value::String("false".into())),
        ("uni", Value::String("żółć😀".into())),
        ("imax", Value::Int(i32::MAX)),
        ("event", Value::Int(42)),
        ("status", Value::String("0001".into())),
        ("empt", Value::String(String::new())),
    ] {
        variables.set(name, &value);
    }
    variables.set("id", Object::Long(77));
    variables.set("deviceId", Object::Long(5));
    variables.set("protocol", Object::string("osmand"));
    variables.set("serverTime", Object::Date(Date::new(1_735_000_001_000)));
    variables.set("deviceTime", Object::Date(Date::new(1_735_000_000_000)));
    variables.set("fixTime", Object::Date(Date::new(1_734_999_990_000)));
    variables.set("outdated", Object::Bool(false));
    variables.set("valid", Object::Bool(true));
    for (name, value) in [
        ("latitude", 52.52),
        ("longitude", 13.405),
        ("altitude", 34.5),
        ("speed", 42.0),
        ("course", 270.25),
        ("accuracy", 0.0),
    ] {
        variables.set(name, Object::Double(value));
    }
    variables.set("address", Object::Null);
    variables.set("type", Object::Null);
    variables.set("network", Object::opaque("org.traccar.model.Network"));
    variables.set("geofenceIds", Object::list(vec![Object::Long(3), Object::Long(9)]));
    variables
}

fn show_all(items: &[Object]) -> String {
    items.iter().map(|item| show(item) + ";").collect()
}

/// Class and value, as the generator prints them.
fn show(value: &Object) -> String {
    match value {
        Object::Null => "null".to_owned(),
        Object::Array(array) => {
            let items: Vec<String> = array.items.borrow().iter().map(show).collect();
            let element = match value.type_name() {
                "[Z" => "boolean",
                "[B" => "byte",
                "[C" => "char",
                "[I" => "int",
                "[J" => "long",
                "[F" => "float",
                "[D" => "double",
                "[[I" => "int[]",
                name => name.trim_end_matches(';'),
            };
            format!("{element}[{}]", items.join(", "))
        }
        Object::List(items) => format!("List{{{}}}", show_all(items)),
        Object::Set(items) => format!("Set{{{}}}", show_all(items)),
        Object::Map(map) => {
            let entries = map.entries.borrow();
            let entries: String =
                entries.iter().map(|(key, value)| format!("{}={};", show(key), show(value))).collect();
            format!("Map{{{entries}}}")
        }
        Object::Range(from, to, small) => {
            let step = if from <= to { 1 } else { -1 };
            let name = if *small { "Integer" } else { "Long" };
            if (from - to).abs() > 1000 {
                return "!error".to_owned(); // The generator ran out of memory.
            }
            let items: String = (0..=(from - to).abs()).map(|i| format!("{name}:{};", from + i * step)).collect();
            format!("List{{{items}}}")
        }
        Object::Pattern(_) => format!("Pattern:{value}"),
        Object::Closure(_) => "Closure".to_owned(),
        Object::Opaque(_) => value.type_name().to_owned(),
        value => format!("{}:{value}", value.type_name()),
    }
}

/// Java's own `sin`, `exp` and so on may differ from the C library in the last digit.
fn nearly_equal(expected: &str, actual: &str) -> bool {
    let number = |text: &str| text.strip_prefix("Double:")?.parse::<f64>().ok();
    match (number(expected), number(actual)) {
        (Some(a), Some(b)) => (a - b).abs() <= a.abs() * 4.0 * f64::EPSILON,
        _ => false,
    }
}

const INEXACT: [&str; 12] =
    ["sin", "cos", "tan", "exp", "log", "pow", "hypot", "cbrt", "sinh", "cosh", "tanh", "toRadians"];

#[test]
fn results_match_jexl() {
    let engines = [
        Engine::new(Options::default()),
        Engine::new(Options { local_variables: true, loops: true, new_instance: true, ..Options::default() }),
    ];
    let mut count = 0;
    let mut wrong = Vec::new();
    for line in include_str!("vectors/expressions.jsonl").lines() {
        let vector: serde_json::Value = serde_json::from_str(line).expect("vectors are valid JSON");
        let (mode, expression) = (vector["m"].as_u64().unwrap(), vector["e"].as_str().unwrap());
        let expected = vector["r"].as_str().unwrap();
        let result = engines[mode as usize].evaluate(expression, variables());
        // Whether Java throws a JexlException or another one makes no difference to Traccar.
        let expected = if expected == "!throw" { "!error" } else { expected };
        let actual = result.as_ref().map_or("!error".to_owned(), show);
        let inexact = INEXACT.iter().any(|name| expression.contains(name));
        if actual != expected && !(inexact && nearly_equal(expected, &actual)) {
            let reason = result.err().map(|error| error.to_string()).unwrap_or_default();
            wrong.push(format!("{mode} {expression:?}\n    JEXL {expected}\n    here {actual} {reason}"));
        }
        count += 1;
    }
    assert!(count > 1000, "only {count} vectors");
    assert!(wrong.is_empty(), "{} of {count} differ:\n{}", wrong.len(), wrong.join("\n"));
}
