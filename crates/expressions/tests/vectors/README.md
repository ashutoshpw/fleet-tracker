# Expression vectors

`expressions.jsonl` holds one expression per line, with the result of the real JEXL 3.7.1 in Traccar's
`ComputedAttributesProvider`:

- `m`: 0 for Traccar's default settings, 1 with local variables, loops and new instances allowed
- `e`: the expression
- `r`: class and value of the result, or `!error` for a `JexlException` and `!throw` for another exception

They were made once by a throwaway Java program that called `ComputedAttributesProvider.compute` with a fixed
position, whose values `tests/vectors.rs` repeats. About a third of the expressions were written by hand to
cover the grammar, the methods and the errors. The others are random combinations of operands, operators and
calls. Results that contain the address of an object were dropped, because they differ from run to run.
