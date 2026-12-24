import { describe, expect, test } from "bun:test";
import { componentNames, getSpec, operations, SPEC_VERSION, validateComponent } from "../src/spec";

describe("OpenAPI spec", () => {
  test("is the pinned Traccar version", () => {
    expect((getSpec().info as { version: string }).version).toBe(SPEC_VERSION);
  });

  test("lists the operations the contract covers", () => {
    expect(operations().length).toBeGreaterThan(100);
  });

  test("every component schema compiles", () => {
    for (const name of componentNames()) {
      expect(() => validateComponent(name, {})).not.toThrow();
    }
  });
});
