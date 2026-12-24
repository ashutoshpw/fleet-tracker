//! No expression may panic, run forever or use much memory.

use std::time::{Duration, Instant};

use fleet_expressions::{Engine, Object, Options, Variables};

fn permissive() -> Options {
    Options { local_variables: true, loops: true, new_instance: true, ..Options::default() }
}

fn variables() -> Variables {
    let mut variables = Variables::default();
    variables.set("adc1", 128);
    variables.set("power", 12.65);
    variables.set("ignition", true);
    variables.set("result", "żółć😀");
    variables.set("address", Object::Null);
    variables.set("geofenceIds", Object::list(vec![Object::Long(3)]));
    variables
}

/// Evaluates on a stack as small as those of the server's worker threads.
fn run(expressions: Vec<String>) -> Vec<Result<String, String>> {
    let evaluate = move || {
        let engine = Engine::new(permissive());
        let evaluate = |expression: &String| {
            let start = Instant::now();
            let result = engine.evaluate(expression, variables());
            let shown: String = expression.chars().take(200).collect();
            assert!(start.elapsed() < Duration::from_secs(10), "too slow: {shown}");
            result.map(|value| value.to_string()).map_err(|error| error.to_string())
        };
        expressions.iter().map(evaluate).collect()
    };
    let thread = std::thread::Builder::new().stack_size(2 << 20).spawn(evaluate).expect("thread starts");
    thread.join().expect("no expression panics")
}

#[test]
fn endless_loops_stop() {
    let expressions = [
        "while (true) {}",
        "while (true) ;",
        "for (;;) { adc1 = adc1 + 1 }",
        "do { x = 1 } while (true)",
        "var f = () -> { while (true) {} }; f()",
        "while (true) { try { missing } catch (var e) { continue } finally { x = 1 } }",
        "try { while (true) {} } catch (var e) { 5 }",
        "try { while (true) {} } finally { while (true) {} }",
    ];
    for (expression, result) in expressions.iter().zip(run(expressions.map(String::from).to_vec())) {
        assert_eq!(result, Err("expression takes too many steps".to_owned()), "{expression}");
    }
}

#[test]
fn endless_recursion_stops() {
    let expressions = [
        "var f = (x) -> f(x + 1); f(1)",
        "function f(x) { g(x) } function g(x) { f(x) } f(1)",
        "f = () -> f(); f()",
        "var f = (x) -> { var g = () -> f(x); g() }; f(1)",
        "var f = (x) -> [f(x)]; f(1)",
    ];
    for (expression, result) in expressions.iter().zip(run(expressions.map(String::from).to_vec())) {
        assert!(result.is_err(), "{expression} gave {result:?}");
    }
}

#[test]
fn large_results_are_refused() {
    let expressions = [
        "var s = 'abc'; while (true) { s = s + s }",
        "var s = 'abc'; while (true) { s += s }",
        "var s = 'abc'; while (true) { s = `${s}${s}` }",
        "var a = [1, 2]; while (true) { a = [a, a, a, a] }",
        "var a = [1, 2]; for (var i = 0; i < 30; i++) { a = [a, a, ...] } a",
        "var a = {1, 2}; for (var i = 0; i < 30; i++) { a = {1: a, 2: a} } a == a",
        "var f = () -> 1; while (true) { var g = f; f = () -> g }",
        "'abc'.repeat(2147483647)",
        "'abc'.repeat(300000).replace('a', 'abc'.repeat(300000))",
        "''.format('%2147483647d', 5)",
        "''.format('%9999d'.repeat(200), 5)",
        "var s = 'x'.repeat(1000000); var m = {:}; for (var i = 0; i < 9000; i++) { m.put(i, s) } m",
        "1e999999999b - 1",
        "1e-999999999b - 1",
        "9e99999999999999999999b",
        "'a'.repeat(5000) =~ '(a+)+b'",
        "'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa' =~ '(?=(a+)+b).*'",
    ];
    for (expression, result) in expressions.iter().zip(run(expressions.map(String::from).to_vec())) {
        assert!(result.is_err() || result.as_deref() == Ok("false"), "{expression} gave a result");
    }
}

#[test]
fn deep_nesting_is_refused() {
    let wrap =
        |open: &str, middle: &str, close: &str| format!("{}{middle}{}", open.repeat(20_000), close.repeat(20_000));
    let expressions = vec![
        wrap("(", "1", ")"),
        wrap("[", "1", "]"),
        wrap("{", "1", "}"),
        wrap("{1:", "1", "}"),
        wrap("-", "1", ""),
        wrap("!", "1", ""),
        wrap("- ", "1", ""),
        wrap("not ", "1", ""),
        wrap("size ", "1", ""),
        wrap("x -> ", "1", ""),
        wrap("() -> {", "1", "}"),
        wrap("if (1) ", "1", ""),
        wrap("while (1) ", "1", ""),
        wrap("try {", "1", "} finally {}"),
        wrap("x = ", "1", ""),
        wrap("math:abs(", "1", ")"),
        wrap("a[", "1", "]"),
        wrap("a.b(", "1", ")"),
        wrap("switch (1) { default -> ", "1", "}"),
        wrap("1 ?: ", "1", ""),
        wrap("@a ", "1", ""),
        wrap("`${", "1", "}`"),
        wrap("new(", "1", ")"),
        "{".repeat(200),
        "{(".repeat(60),
    ];
    for (index, result) in run(expressions).into_iter().enumerate() {
        assert!(result.is_err(), "expression {index} gave {result:?}");
    }
}

/// What people really write in long chains keeps working.
#[test]
fn long_chains_work() {
    let expressions = vec![
        format!("0{}", " + 1".repeat(1000)),
        format!("{}0", "adc1 == 5 ? 1 : ".repeat(300)),
        format!("if (adc1 == 5) 1{} else 7", " else if (adc1 == 5) 1".repeat(300)),
        format!("true{}", " && true".repeat(1000)),
        format!("result{}", ".toString()".repeat(300)),
        "x = 1; ".repeat(1000) + "x",
        format!("{}1{}", "(".repeat(40), ")".repeat(40)),
    ];
    let expected = ["1000", "0", "7", "true", "żółć😀", "1", "1"];
    for (result, expected) in run(expressions).into_iter().zip(expected) {
        assert_eq!(result.as_deref(), Ok(expected));
    }
}

/// xorshift, so that a failure can be repeated.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit.max(1) as u64) as usize
    }
}

#[test]
fn damaged_expressions_do_not_panic() {
    let vectors: Vec<Vec<char>> = include_str!("vectors/expressions.jsonl")
        .lines()
        .map(|line| {
            let vector: serde_json::Value = serde_json::from_str(line).expect("vectors are valid JSON");
            vector["e"].as_str().unwrap_or_default().chars().collect()
        })
        .collect();
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let symbols: Vec<char> = "(){}[]<>=!~^$?:;.,'\"`\\/*#@&|+-%0129eExXlhfdbnaż😀 \n\t\u{0}".chars().collect();
    let mut expressions = Vec::new();
    for _ in 0..30_000 {
        let mut text = vectors[random.below(vectors.len())].clone();
        for _ in 0..=random.below(4) {
            let at = random.below(text.len() + 1);
            match random.below(4) {
                0 if at < text.len() => drop(text.remove(at)),
                1 => text.insert(at, symbols[random.below(symbols.len())]),
                2 => text.truncate(at),
                _ => {
                    let other = &vectors[random.below(vectors.len())];
                    let start = random.below(other.len());
                    text.splice(at..at, other[start..].iter().copied());
                }
            }
        }
        expressions.push(text.into_iter().collect());
    }
    run(expressions);
}
