# fleet-expressions

Evaluates Traccar's computed attributes. Traccar uses Apache Commons JEXL; this crate follows JEXL 3.7.1 with Traccar's settings and sandbox.

```rust
let engine = Engine::new(Options::default()); // Send + Sync, keeps parsed expressions
let mut variables = Variables::default();
variables.set("speed", 42.0);
let result = engine.evaluate("speed * 1.852 > 50 ? 'fast' : 'slow'", variables)?;
```

`fleet-processing` fills in the variables of a position, so most code does not need this crate directly.

## What is different from JEXL

- One evaluation may take 100,000 steps (`Options::step_limit`), nest 64 brackets deep, and build text of 1 MB or collections of 10,000 items. JEXL has none of these limits.
- Expressions cannot change a date (`fixTime.time = 0`). In Traccar that changes the position itself.
- A collection cannot be put into an existing map (`map.put('a', [1])`). Literals can hold collections.
- `try` with resources, `=>`, `entrySet()`, `chars()`, `lines()` and a few methods for code points are missing.
- Values of `Math.sin`, `exp` and the like can differ in the last digit.

## JEXL behaviour that surprises

These are the same here as in Traccar:

- `Math.abs(x)` is null, because `Math` is an undefined variable. The function is `math:abs(x)`.
- An unknown method answers null, while an unknown property is an error.
- Lists and ranges have no methods and no elements in the sandbox: `geofenceIds.size()` is null and `for (i : 1..5)` does nothing. `size(geofenceIds)` and `3L =~ geofenceIds` work.
- `if (a) ; else b` runs `b` when `a` is true.

## Tests

`cargo test -p fleet-expressions`. `tests/vectors` holds 12,500 expressions with the results of the real JEXL.
