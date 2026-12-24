//! The engine itself: options, cache and conversions of results.

use fleet_core::date::Date;
use fleet_core::model::Value;
use fleet_expressions::{Engine, Error, Object, Options, Variables};
use serde_json::json;

fn evaluate(options: Options, expression: &str) -> Result<Object, Error> {
    let mut variables = Variables::default();
    variables.set("adc1", 128);
    Engine::new(options).evaluate(expression, variables)
}

fn text(options: Options, expression: &str) -> Result<String, String> {
    evaluate(options, expression).map(|value| value.to_string()).map_err(|error| error.to_string())
}

#[test]
fn features_are_off_until_allowed() {
    let local_variables = Options { local_variables: true, ..Options::default() };
    let loops = Options { loops: true, ..Options::default() };
    let new_instance = Options { new_instance: true, ..Options::default() };
    let cases = [
        ("var x = 5; x", "5", "local variables are not allowed", local_variables.clone()),
        ("let x = 5; x", "5", "local variables are not allowed", local_variables.clone()),
        ("((x) -> x)(5)", "5", "local variables are not allowed", local_variables),
        ("i = 0; while (i < 5) { i++ } i", "5", "loops are not allowed", loops.clone()),
        ("i = 0; do { i++ } while (i < 5); i", "5", "loops are not allowed", loops.clone()),
        ("for (i : [1, 5]) { i }", "5", "loops are not allowed", loops),
        ("new('java.lang.Integer', '5')", "5", "creating objects is not allowed", new_instance),
    ];
    for (expression, expected, refused, allowed) in cases {
        assert_eq!(text(allowed, expression).as_deref(), Ok(expected), "{expression}");
        assert_eq!(text(Options::default(), expression), Err(refused.to_owned()), "{expression}");
    }
}

#[test]
fn step_limit_applies() {
    let options = |step_limit| Options { loops: true, step_limit, ..Options::default() };
    let expression = "i = 0; while (i < 100) { i = i + 1 } i";
    assert_eq!(text(options(5000), expression).as_deref(), Ok("100"));
    assert_eq!(text(options(500), expression), Err("expression takes too many steps".to_owned()));
}

#[test]
fn changes_stay_inside_one_evaluation() {
    let engine = Engine::new(Options::default());
    let mut variables = Variables::default();
    variables.set("adc1", 1);
    for _ in 0..3 {
        let result = engine.evaluate("adc1 = adc1 + 1; adc1", variables.clone());
        assert_eq!(result.map(|value| value.to_string()).as_deref(), Ok("2"));
    }
}

#[test]
fn any_cache_size_works() {
    for (cache_size, cache_threshold) in [(0, 1024), (1, 1024), (3, 1024), (3, 0)] {
        let engine = Engine::new(Options { cache_size, cache_threshold, ..Options::default() });
        for round in 0..3 {
            for number in 0..5 {
                let result = engine.evaluate(&format!("{number} + 1"), Variables::default());
                assert_eq!(result.map(|value| value.to_string()), Ok((number + 1).to_string()), "round {round}");
            }
        }
    }
}

#[test]
fn threads_can_share_an_engine() {
    let engine = Engine::new(Options { cache_size: 2, ..Options::default() });
    std::thread::scope(|scope| {
        for thread in 0..4 {
            let engine = &engine;
            scope.spawn(move || {
                for number in 0..200 {
                    let result = engine.evaluate(&format!("{} * 2", number % 5), Variables::default());
                    assert_eq!(result.map(|value| value.to_string()), Ok((number % 5 * 2).to_string()), "{thread}");
                }
            });
        }
    });
}

#[test]
fn results_become_attributes() {
    let value = |expression: &str| evaluate(Options::default(), expression).map(|value| value.to_value());
    assert_eq!(value("adc1 + 1"), Ok(Value::Int(129)));
    assert_eq!(value("5L"), Ok(Value::Long(5)));
    assert_eq!(value("2.5"), Ok(Value::Double(2.5)));
    assert_eq!(value("1.1f"), Ok(Value::Double(1.1)));
    assert_eq!(value("1.5b"), Ok(Value::Double(1.5)));
    assert_eq!(value("adc1 > 5"), Ok(Value::Bool(true)));
    assert_eq!(value("'a' + 1"), Ok(Value::String("a1".into())));
}

#[test]
fn results_become_json() {
    let json = |expression: &str| evaluate(Options::default(), expression).map(|value| value.to_json());
    assert_eq!(json("null"), Ok(json!(null)));
    assert_eq!(json("[1, 2.5]"), Ok(json!([1, 2.5])));
    assert_eq!(json("{'a': [true, null], 'b': 'x'}"), Ok(json!({ "a": [true, null], "b": "x" })));
}

#[test]
fn attributes_become_objects() {
    let nested = Value::Json(json!({ "a": [1, "x"] }));
    let mut variables = Variables::default();
    variables.set("nested", &nested);
    variables.set("time", Some(Date::new(0)));
    variables.set("nothing", None::<&str>);
    let engine = Engine::new(Options::default());
    let result = |expression: &str| {
        engine.evaluate(expression, variables.clone()).map(|value| value.to_string()).unwrap_or_else(|_| "error".into())
    };
    assert_eq!(result("size(nested.a)"), "2");
    assert_eq!(result("time"), "Thu Jan 01 00:00:00 UTC 1970");
    assert_eq!(result("nothing == null"), "true");
}
