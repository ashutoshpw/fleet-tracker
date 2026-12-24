import { describe, expect, test } from "bun:test";
import { diffShape, shapeOf } from "../src/shape";

// The shape rules on their own, without a server.
describe("shapes", () => {
  test("null matches any type, but the key must be there", () => {
    expect(diffShape(shapeOf({ phone: null }), { phone: "+1" })).toEqual([]);
    expect(diffShape(shapeOf({ phone: "+1" }), { phone: null })).toEqual([]);
    expect(diffShape(shapeOf({ phone: "+1" }), { phone: 1 })).toHaveLength(1);
    expect(diffShape(shapeOf({ phone: null }), {})).toEqual(["$.phone: missing"]);
  });

  test("attributes are free-form, except a position's", () => {
    const device = { id: 1, attributes: { a: 1 } };
    expect(shapeOf(device)).toEqual({ id: "integer|number", attributes: "object" });
    expect(diffShape(shapeOf(device), { id: 2, attributes: { b: "x" } })).toEqual([]);
    expect(diffShape(shapeOf(device), { id: 2, attributes: [] })).toHaveLength(1);

    const position = { fixTime: "2026-12-24T13:48:07.000+00:00", deviceTime: "2026-12-24T13:48:07.000+00:00", protocol: "osmand", attributes: { batteryLevel: 80 } };
    expect(diffShape(shapeOf(position), { ...position, attributes: { batteryLevel: 79, extra: true } })).toEqual([
      "$.attributes.extra: not in the recorded contract",
    ]);
    expect(diffShape(shapeOf(position), { ...position, attributes: {} })).toEqual(["$.attributes.batteryLevel: missing"]);
  });

  test("arrays are merged from every element and every element is checked", () => {
    const recorded = shapeOf([{ a: 1, b: null }, { b: "x", c: true }]);
    expect(recorded).toEqual([{ a: "integer|number", b: "string", c: "boolean" }]);
    expect(diffShape(recorded, [{ a: 1, b: "y", c: false }, { a: 2, b: "z", c: "no" }])).toEqual([
      '$[1].c: expected "boolean", got "string"',
    ]);
    expect(diffShape(recorded, [])).toHaveLength(1);
    expect(diffShape([], [{ anything: 1 }])).toEqual([]);
  });

  test("times must be written the way Traccar writes them", () => {
    const recorded = shapeOf({ t: "2026-12-24T13:48:07.000+00:00" });
    expect(recorded).toEqual({ t: "string:datetime" });
    expect(diffShape(recorded, { t: "2026-12-24T13:48:07.123+05:30" })).toEqual([]);
    expect(diffShape(recorded, { t: "2026-12-24T13:48:07.000Z" })).toHaveLength(1);
    expect(diffShape(recorded, { t: "2026-12-24T13:48:07+00:00" })).toHaveLength(1);
  });
});
