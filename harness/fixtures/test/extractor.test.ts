import { describe, expect, test } from "bun:test";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { tokenize } from "../tools/lexer";
import { parseExpression, parseJava } from "../tools/parser";
import { type EvalScope, evaluate, javaFloatingToString, toJson } from "../tools/evaluate";
import { ConstantTable } from "../tools/constants";
import { interpretClass } from "../tools/interpret";
import { validateAll } from "../tools/validate";

const noScope: EvalScope = { resolve: () => undefined };
const ev = (src: string, scope = noScope) => toJson(evaluate(parseExpression(src), scope));

describe("lexer", () => {
  test("string escapes: \\r \\n \\t octal and unicode", () => {
    const [t] = tokenize(String.raw`"a\r\nb\t\0\101\u00e9\u0008\\"`);
    expect(t.kind).toBe("string");
    expect(t.value).toBe("a\r\nb\t\0A\u00e9\b\\");
  });

  test("comments are skipped, including tokens inside them", () => {
    const toks = tokenize(`a /* verifyDecode("x") */ b // c "d"\n e`);
    expect(toks.filter((t) => t.kind !== "eof").map((t) => t.text)).toEqual(["a", "b", "e"]);
  });

  test("text block strips incidental indentation and keeps escapes", () => {
    const src = 'x = """\n        line1\n          line2 \\t\n        end\\\n        joined\n        """;';
    const t = tokenize(src).find((x) => x.kind === "string")!;
    expect(t.textBlock).toBe(true);
    expect(t.value).toBe("line1\n  line2 \t\nendjoined\n");
  });

  test("numeric literals with suffixes and underscores", () => {
    expect(tokenize("0xFFFFFFFFL 1_000 1.5f 2e3 .5 07").filter((t) => t.kind === "number").map((t) => t.text))
      .toEqual(["0xFFFFFFFFL", "1_000", "1.5f", "2e3", ".5", "07"]);
  });

  test("line numbers count newlines inside block comments and text blocks", () => {
    const toks = tokenize('/*\n\n*/ a\n"""\nx\n""" b');
    expect(toks[0].line).toBe(3);
    expect(toks.find((t) => t.text === "b")!.line).toBe(6);
  });
});

describe("evaluator (Java semantics)", () => {
  test("int overflow, long, hex", () => {
    expect(ev("0xFFFFFFFF")).toEqual({ type: "int", value: -1 });
    expect(ev("0xFFFFFFFFL")).toEqual({ type: "long", value: 4294967295 });
    expect(ev("2147483647 + 1")).toEqual({ type: "int", value: -2147483648 });
    expect(ev("644515 * 60000L")).toEqual({ type: "long", value: 38670900000 });
    expect(ev("-2147483648")).toEqual({ type: "int", value: -2147483648 });
    expect(ev("0x7fffffffffffffffL")).toEqual({ type: "long", value: "9223372036854775807" });
  });

  test("division, promotion and casts", () => {
    expect(ev("7 / 2")).toEqual({ type: "int", value: 3 });
    expect(ev("-7 / 2")).toEqual({ type: "int", value: -3 });
    expect(ev("81 / 255.0")).toEqual({ type: "double", value: 81 / 255 });
    expect(ev("(byte) 0x80")).toEqual({ type: "byte", value: -128 });
    expect(ev("(short) 70000")).toEqual({ type: "short", value: 4464 });
    expect(ev("(int) 3.9")).toEqual({ type: "int", value: 3 });
    expect(ev("1.1f")).toEqual({ type: "float", value: 1.1 });
    expect(ev("1 << 33")).toEqual({ type: "int", value: 2 });
    expect(ev("-1 >>> 28")).toEqual({ type: "int", value: 15 });
  });

  test("string concatenation uses Java's toString", () => {
    expect(ev('"temp" + 1')).toEqual({ type: "string", value: "temp1" });
    expect(ev('"x" + 1.0')).toEqual({ type: "string", value: "x1.0" });
    expect(ev('"x" + 1 + 2')).toEqual({ type: "string", value: "x12" });
    expect(ev('1 + 2 + "x"')).toEqual({ type: "string", value: "3x" });
    expect(ev("\"c\" + 'a'")).toEqual({ type: "string", value: "ca" });
    expect(javaFloatingToString(1e7, false)).toBe("1.0E7");
    expect(javaFloatingToString(0.001, false)).toBe("0.001");
    expect(javaFloatingToString(0.0001, false)).toBe("1.0E-4");
    expect(javaFloatingToString(123.456, false)).toBe("123.456");
    expect(javaFloatingToString(Math.fround(0.1), true)).toBe("0.1");
  });

  test("UnitsConverter and String.replace", () => {
    expect(ev("UnitsConverter.knotsFromKph(55)")).toEqual({ type: "double", value: 55 * 0.539957 });
    expect(ev('"a\\nb".replace("\\n", "\\r\\n")')).toEqual({ type: "string", value: "a\r\nb" });
  });
});

describe("parser", () => {
  test("generics, casts, lambdas and method refs", () => {
    const unit = parseJava(`
      class A {
        private final Map<String, List<Integer>> m = new HashMap<>();
        void f() {
          List<List<String>> x = null;
          var y = (MqttPublishMessage) encoder.encodeCommand(command);
          when(a.b(any(), any())).thenAnswer(inv -> inv.getArgument(0));
          var z = Arrays.stream(s).map(String::trim).toArray(String[]::new);
          int w = (int) -1;
        }
      }`);
    const f = unit.classes[0].members.find((m) => m.kind === "method")!;
    expect(f.kind === "method" && f.body!.map((s) => s.k)).toEqual(["local", "local", "expr", "local", "local"]);
  });

  test("enum bodies and records", () => {
    const unit = parseJava("enum E { A(1), B { }, C; int v; } record R(int a) { R { } }");
    expect(unit.classes.map((c) => c.name)).toEqual(["E", "R"]);
  });
});

// A miniature Traccar: constants and a test class exercising most helpers.
function constants(): ConstantTable {
  const table = new ConstantTable();
  table.add(parseJava(`
    package org.traccar.model;
    public class Position {
      public static final String KEY_POWER = "power";
      public static final String KEY_ALARM = "alarm";
      public static final String PREFIX_TEMP = "temp";
      public static final String ALARM_SOS = "sos";
      public static final String ALARM_LOW = "lowBattery";
    }`), "Position.java");
  table.add(parseJava(`
    public class Command {
      public static final String TYPE_ENGINE_STOP = "engineStop";
      public static final String KEY_DATA = "data";
    }`), "Command.java");
  return table;
}

const TEST_SOURCE = `
package org.traccar.protocol;
public class FooProtocolDecoderTest extends ProtocolTest {

    @Test
    public void testDecode() throws Exception {

        var decoder = inject(new FooProtocolDecoder(null));

        verifyDecode(decoder, binary(
                "ABCD", // first half
                "EF01"));

        decoder.setModelOverride("X1");

        verifyDecode(decoder, text("$GPRMC,1\\r\\n"),
                position().location("2017-01-01T00:00:00.000Z", true, 1.0, 2.0));

        verifyDecode(decoder, buffer("\\u00ff\\u20ac"),
                position(Checks.NONE).attribute(Position.PREFIX_TEMP + 1, 25.5)
                        .attribute(Position.KEY_ALARM, Position.ALARM_SOS + "," + Position.ALARM_LOW)
                        .attribute("count", 7L)
                        .network(network().cell(cell().mcc(250).mnc(1).lac(2).cid(3))));

        var expected = positions(2, Checks.ATTRIBUTES);
        expected[1].attribute(Position.KEY_POWER, (short) 12);
        verifyDecode(decoder, concatenateBuffers(buffer("[A"), binary("00ff"), buffer("]")), expected);

        decoder = inject(new FooProtocolDecoder(null));

        verifyDecode(decoder, request(HttpMethod.POST, "/api",
                new ReadOnlyHttpHeaders(true, "Content-Type", "application/json"),
                buffer("{\\"a\\":1}")));
    }

    @Test
    public void testHelper() {
        assertEquals(1, FooProtocolDecoder.helper());
    }
}
`;

describe("interpreter", () => {
  const unit = parseJava(TEST_SOURCE);
  const { cases, methods } = interpretClass(TEST_SOURCE, "FooProtocolDecoderTest.java", unit.classes[0], constants());

  test("one case per verify call, with sessions and steps", () => {
    expect(cases.length).toBe(5);
    expect(cases.map((c) => [c.handler.session, c.handler.step])).toEqual([
      ["FooProtocolDecoderTest.testDecode#1", 1],
      ["FooProtocolDecoderTest.testDecode#1", 2],
      ["FooProtocolDecoderTest.testDecode#1", 3],
      ["FooProtocolDecoderTest.testDecode#1", 4],
      ["FooProtocolDecoderTest.testDecode#2", 1],
    ]);
    expect(cases.every((c) => !c.unparsed)).toBe(true);
  });

  test("binary concatenation is lowercased and comments ignored", () => {
    expect(cases[0].input).toEqual({ type: "binary", hex: "abcdef01" });
    expect(cases[0].verify).toBe("null");
    expect(cases[0].source.line).toBe(10);
  });

  test("text keeps escapes; config is snapshotted", () => {
    expect(cases[1].input).toEqual({ type: "text", text: "$GPRMC,1\r\n" });
    expect(cases[0].config).toBeUndefined();
    expect(cases[1].config).toEqual([{ method: "setModelOverride", args: [{ type: "string", value: "X1" }] }]);
    expect(cases[1].expect.positions![0].location).toEqual({
      fixTime: "2017-01-01T00:00:00.000Z", fixTimeMs: Date.UTC(2017, 0, 1), valid: true, latitude: 1, longitude: 2,
    });
  });

  test("buffer is ISO-8859-1 with '?' for unmappable characters", () => {
    expect(cases[2].input).toEqual({ type: "buffer", text: "\u00ff\u20ac", hex: "ff3f" });
  });

  test("attributes resolve constants and keep Java types", () => {
    const p = cases[2].expect.positions![0];
    expect(p.checks).toBe("none");
    expect(p.attributes).toEqual([
      { key: "temp1", keyRef: "Position.PREFIX_TEMP + 1", value: 25.5, type: "double" },
      { key: "alarm", keyRef: "Position.KEY_ALARM", value: "sos,lowBattery", type: "string" },
      { key: "count", value: 7, type: "long" },
    ]);
    expect(p.network).toEqual({ mode: "match", cells: [{ mcc: 250, mnc: 1, lac: 2, cid: 3 }], wifi: [] });
  });

  test("expectation arrays are mutable like Java's", () => {
    const c = cases[3];
    expect(c.verify).toBe("positions");
    expect(c.expect.positions).toEqual([
      { checks: "attributes" },
      { checks: "attributes", attributes: [{ key: "power", keyRef: "Position.KEY_POWER", value: 12, type: "short" }] },
    ]);
    expect(c.input).toMatchObject({ type: "binary", hex: "5b4100ff5d" });
  });

  test("reassigned decoder starts a new session without old config", () => {
    const c = cases[4];
    expect(c.config).toBeUndefined();
    expect(c.input).toEqual({
      type: "http", method: "POST", url: "/api", headers: [["Content-Type", "application/json"]],
      body: { type: "buffer", text: '{"a":1}', hex: "7b2261223a317d" },
    });
  });

  test("helper unit tests are reported as skipped", () => {
    const helper = methods.find((m) => m.method === "testHelper")!;
    expect(helper.cases).toBe(0);
    expect(helper.skipped).toBeDefined();
  });
});

test("unknown helpers and control flow are kept verbatim under unparsed", () => {
  const src = `
  public class QuxProtocolDecoderTest extends ProtocolTest {
    @Test
    public void testDecode() throws Exception {
        var decoder = inject(new QuxProtocolDecoder(null));
        verifyDecode(decoder, binary("00"), position().somethingNew(1), position("x", 1));
        verifyDecode(decoder, binary("0"));
        for (int i = 0; i < 2; i++) {
            verifyDecode(decoder, binary("01"));
        }
        verifyDecode(decoder, binary("02"));
    }
  }`;
  const unit = parseJava(src);
  const { cases, methods } = interpretClass(src, "QuxProtocolDecoderTest.java", unit.classes[0], constants());
  expect(cases.length).toBe(3);
  expect(cases[0].expect.count).toBe(2);
  expect(cases[0].unparsed!.map((u) => [u.what, u.raw])).toEqual([
    ["expect", "position().somethingNew(1)"],
    ["expect", 'position("x", 1)'],
  ]);
  expect(cases[1].unparsed![0].reason).toContain("invalid hex");
  // the loop body is not extracted, and every later case is flagged
  expect(methods[0].statements[0].reason).toBe("control flow 'for'");
  expect(cases[2].unparsed![0].reason).toContain("not extracted");
});

describe("encoders and frame decoders", () => {
  const src = `
  public class BarProtocolEncoderTest extends ProtocolTest {
    @Test
    public void testEncode() throws Exception {
        var channel = channel(inject(new BarProtocolEncoder(null)));
        Command command = new Command();
        command.setDeviceId(1);
        command.setType(Command.TYPE_ENGINE_STOP);
        command.set(Command.KEY_DATA, "abc");
        verifyEncode(channel, command, text("STOP,abc#"));
        var frames = channel(new BarFrameDecoder());
        verifyDecode(frames, binary("0102"), binary("01"), binary("02"));
    }
  }`;
  const unit = parseJava(src);
  const { cases } = interpretClass(src, "BarProtocolEncoderTest.java", unit.classes[0], constants());

  test("encoder command and expected text message", () => {
    expect(cases[0].kind).toBe("encoder");
    expect(cases[0].input).toEqual({
      type: "command",
      command: {
        deviceId: { type: "int", value: 1 },
        type: { type: "string", value: "engineStop" },
        attributes: [{ key: "data", keyRef: "Command.KEY_DATA", value: { type: "string", value: "abc" } }],
      },
    });
    expect(cases[0].expect).toEqual({ count: 1, messages: [{ type: "text", text: "STOP,abc#" }] });
  });

  test("frame decoder splits", () => {
    expect(cases[1].kind).toBe("frame");
    expect(cases[1].handler.injected).toBe(false);
    expect(cases[1].expect.frames).toEqual([{ type: "binary", hex: "01" }, { type: "binary", hex: "02" }]);
  });
});

// Checks against the committed fixtures (and, when the Traccar sources are
// present, against a fresh extraction).
const FIXTURES = resolve(import.meta.dir, "..");
describe("committed fixtures", () => {
  test("validate against the schema", () => {
    expect(validateAll()).toEqual([]);
  });

  test("gt06 spot checks", () => {
    const doc = JSON.parse(readFileSync(join(FIXTURES, "protocols/gt06.json"), "utf8"));
    expect(doc.source).toBe("traccar v6.18.1, Apache-2.0");
    const iccid = doc.cases.find((c: any) => c.input.hex === "79790010940a8996802200258125183f0005882f0d0a");
    expect(iccid.expect.positions[0]).toEqual({
      checks: "attributes",
      attributes: [{ key: "iccid", keyRef: "Position.KEY_ICCID", value: "8996802200258125183", type: "string" }],
    });
    // upper-case hex in the Java source is lowercased
    expect(doc.cases.some((c: any) => c.input.hex?.startsWith("787803691604130318491475905bd30e"))).toBe(true);
  });

  const traccar = process.env.TRACCAR_SRC ?? join(FIXTURES, ".traccar");
  const haveTraccar = existsSync(join(traccar, "src/test/java/org/traccar/protocol"));
  test.skipIf(!haveTraccar)("every verifyDecode/verifyEncode call site is a case", () => {
    const dir = join(traccar, "src/test/java/org/traccar/protocol");
    const want = new Set<string>();
    for (const f of readdirSync(dir).filter((x) => /(ProtocolDecoder|FrameDecoder|ProtocolEncoder|FrameEncoder)Test\.java$/.test(x))) {
      const toks = tokenize(readFileSync(join(dir, f), "utf8"));
      toks.forEach((t, i) => {
        if (t.kind === "ident" && /^verify(Decode|Encode)$/.test(t.text) && toks[i + 1]?.text === "(") want.add(`${f}:${t.line}`);
      });
    }
    const got = new Set<string>();
    for (const f of readdirSync(join(FIXTURES, "protocols"))) {
      for (const c of JSON.parse(readFileSync(join(FIXTURES, "protocols", f), "utf8")).cases) got.add(`${c.source.file.split("/").pop()}:${c.source.line}`);
    }
    expect([...want].filter((w) => !got.has(w))).toEqual([]);
    expect(got.size).toBe(want.size);
  });

  test.skipIf(!haveTraccar)("regeneration produces no diff", async () => {
    const { extract } = await import("../tools/extract");
    const { files } = extract(traccar);
    for (const [p, content] of files) expect(readFileSync(join(FIXTURES, p), "utf8") === content).toBe(true);
  });
});
