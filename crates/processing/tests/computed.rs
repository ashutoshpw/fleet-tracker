//! Traccar's `ComputedAttributesProviderTest`, and the answer of the test endpoint.

mod common;

use common::{NOW, World, position, with};
use fleet_core::model::{Position, Value};
use fleet_processing::ComputedAttributes;
use fleet_processing::model::Attribute;
use serde_json::json;

fn attribute(expression: &str, kind: &str) -> Attribute {
    Attribute { expression: Some(expression.into()), kind: Some(kind.into()), ..Default::default() }
}

fn sample() -> Position {
    with(position(0), |p| {
        p.speed = 42.0;
        p.valid = false;
        p.set("adc1", 128);
        p.set("booleanFlag", true);
        p.set("adc2", 100);
        p.set("bitFlag", 7);
        p.set("event", 42);
        p.set("result", "success");
    })
}

#[test]
fn expressions() {
    let world = World::new(&[]);
    let provider = ComputedAttributes::new(&world.config);
    let position = sample();
    let compute = |expression| provider.compute(&attribute(expression, "string"), &position, &world).unwrap().unwrap();
    assert_eq!(compute("adc1").to_value(), Value::Int(128));
    assert_eq!(compute("!booleanFlag").to_value(), Value::Bool(false));
    assert_eq!(compute("adc2 * 2 + 50").to_value(), Value::Int(250));
    assert_eq!(compute("(bitFlag & 4) != 0").to_value(), Value::Bool(true));
    assert_eq!(compute("event == 42 ? \"lowBattery\" : null").to_value(), Value::String("lowBattery".into()));
    assert_eq!(compute("speed > 5 && valid").to_value(), Value::Bool(false));
    assert_eq!(compute("fixTime.time").to_value(), Value::Long(NOW));
    assert_eq!(compute("math:pow(adc1, 2)").to_value(), Value::Double(16384.0));
    for change in ["adc1 = 256", "result = \"fail\"", "fixTime = \"2017-10-18 10:00:01\""] {
        compute(change);
    }
    assert_eq!(position, sample());
    assert!(provider.compute(&Attribute::default(), &position, &world).is_err());
}

#[test]
fn options_come_from_the_configuration() {
    let run = |settings: &[(&str, &str)], expression| {
        let world = World::new(settings);
        let provider = ComputedAttributes::new(&world.config);
        provider.compute(&attribute(expression, "string"), &sample(), &world).unwrap().is_ok()
    };
    for (key, expression) in [
        ("processing.computedAttributes.localVariables", "var x = 1; x"),
        ("processing.computedAttributes.loops", "while (false) {}"),
        ("processing.computedAttributes.newInstanceCreation", "new('java.util.Date', 0)"),
    ] {
        assert!(!run(&[], expression), "{key}");
        assert!(run(&[(key, "true")], expression), "{key}");
    }
}

#[test]
fn test_endpoint() {
    let world = World::new(&[]);
    let provider = ComputedAttributes::new(&world.config);
    let test = |expression, kind| provider.test(&attribute(expression, kind), &sample(), &world);
    assert_eq!(test("adc1 * 2", "number").unwrap(), Some(json!(256)));
    assert_eq!(test("speed > 5", "boolean").unwrap(), Some(json!(true)));
    assert_eq!(test("adc1 * 2", "string").unwrap(), Some(json!("256")));
    assert_eq!(test("null", "string").unwrap(), None);
    assert!(test("adc1 +", "string").is_err());
}
