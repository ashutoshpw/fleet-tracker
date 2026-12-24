#!/usr/bin/env bun
// Extracts Traccar's protocol test vectors into JSON fixtures.
//
//   bun run extract            write protocols/*.json and index.json
//   bun run extract --check    regenerate in memory and fail if anything differs
//
// Traccar sources are read from $TRACCAR_SRC, --traccar=<dir>, or
// harness/fixtures/.traccar (see `bun run fetch-traccar`).

import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { spawnSync } from "node:child_process";
import { loadConstants } from "./constants";
import { type FixtureCase, type MethodReport, interpretClass } from "./interpret";
import { parseJava } from "./parser";
import { loadProtocolMap, nameFromClass } from "./protocols";

export const TRACCAR_VERSION = "6.18.1";
export const SOURCE_NOTE = `traccar v${TRACCAR_VERSION}, Apache-2.0`;

const FIXTURES_DIR = resolve(import.meta.dir, "..");
const TEST_DIR = "src/test/java/org/traccar/protocol";
const MAIN_DIR = "src/main/java";

function listJava(root: string, dir: string): string[] {
  const out: string[] = [];
  const walk = (d: string) => {
    for (const ent of readdirSync(join(root, d), { withFileTypes: true }).sort((a, b) => (a.name < b.name ? -1 : 1))) {
      const p = join(d, ent.name);
      if (ent.isDirectory()) walk(p);
      else if (ent.name.endsWith(".java")) out.push(p);
    }
  };
  walk(dir);
  return out;
}

function caseIsStructured(c: FixtureCase): boolean {
  return !c.unparsed || c.unparsed.length === 0;
}

export interface ExtractResult {
  files: Map<string, string>; // path relative to FIXTURES_DIR -> content
  totals: Record<string, number>;
}

export function extract(traccarRoot: string): ExtractResult {
  const mainFiles = listJava(traccarRoot, MAIN_DIR);
  const constants = loadConstants(traccarRoot, mainFiles, parseJava);
  const protocolMap = loadProtocolMap(join(traccarRoot, MAIN_DIR, "org/traccar/protocol"));

  const testFiles = readdirSync(join(traccarRoot, TEST_DIR))
    .filter((f) => /(ProtocolDecoder|FrameDecoder|ProtocolEncoder|FrameEncoder)Test\.java$/.test(f))
    .sort();

  const byProtocol = new Map<string, { cases: FixtureCase[]; testFiles: Set<string>; handlers: Map<string, string[]> }>();
  const methods: MethodReport[] = [];
  const unmapped: string[] = [];
  const parseErrors: { file: string; error: string }[] = [];

  for (const f of testFiles) {
    const rel = `${TEST_DIR}/${f}`;
    const source = readFileSync(join(traccarRoot, rel), "utf8");
    let unit;
    try {
      unit = parseJava(source);
    } catch (e) {
      parseErrors.push({ file: rel, error: (e as Error).message });
      continue;
    }
    for (const cls of unit.classes) {
      const { cases, methods: m } = interpretClass(source, rel, cls, constants);
      for (const r of m) methods.push({ ...r, class: rel });
      for (const c of cases) {
        const candidates = protocolMap.protocolsFor(c.handler.class);
        let protocol = candidates[0];
        if (!protocol) {
          // Fall back to the test class prefix, e.g. FooProtocolDecoderTest -> foo
          const prefix = cls.name.replace(/(ProtocolDecoder|FrameDecoder|ProtocolEncoder|FrameEncoder)Test$/, "");
          protocol = nameFromClass(prefix + "Protocol");
          unmapped.push(`${c.handler.class} (${rel}) -> ${protocol}`);
        }
        if (!byProtocol.has(protocol)) byProtocol.set(protocol, { cases: [], testFiles: new Set(), handlers: new Map() });
        const entry = byProtocol.get(protocol)!;
        entry.cases.push(c);
        entry.testFiles.add(rel);
        entry.handlers.set(c.handler.class, candidates);
      }
    }
  }

  const files = new Map<string, string>();
  const indexProtocols: Record<string, unknown> = {};
  const totals = { protocols: 0, testFiles: testFiles.length, cases: 0, structured: 0, withUnparsed: 0, decoder: 0, frame: 0, encoder: 0, frameEncoder: 0, disabled: 0 };

  for (const protocol of [...byProtocol.keys()].sort()) {
    const entry = byProtocol.get(protocol)!;
    // Order: test file, then source line (stable).
    const cases = entry.cases
      .map((c, i) => ({ c, i }))
      .sort((a, b) => (a.c.source.file < b.c.source.file ? -1 : a.c.source.file > b.c.source.file ? 1 : a.c.source.line - b.c.source.line || a.i - b.i))
      .map(({ c }, index) => ({ index, ...c }));
    const handlers: Record<string, string[]> = {};
    for (const k of [...entry.handlers.keys()].sort()) handlers[k] = entry.handlers.get(k)!;
    const doc = {
      source: SOURCE_NOTE,
      protocol,
      protocolClass: protocolMap.protocols.get(protocol) ?? null,
      testFiles: [...entry.testFiles].sort(),
      handlers,
      cases,
    };
    files.set(`protocols/${protocol}.json`, JSON.stringify(doc, null, 2) + "\n");

    const structured = cases.filter(caseIsStructured).length;
    const kinds = { decoder: 0, frame: 0, encoder: 0, frameEncoder: 0 };
    for (const c of cases) kinds[c.kind]++;
    const disabled = cases.filter((c) => c.test.disabled).length;
    indexProtocols[protocol] = {
      file: `protocols/${protocol}.json`,
      testFiles: doc.testFiles,
      cases: cases.length,
      structured,
      withUnparsed: cases.length - structured,
      ...kinds,
      disabled,
    };
    totals.protocols++;
    totals.cases += cases.length;
    totals.structured += structured;
    totals.withUnparsed += cases.length - structured;
    for (const k of Object.keys(kinds) as (keyof typeof kinds)[]) totals[k] += kinds[k];
    totals.disabled += disabled;
  }

  const skippedMethods = methods
    .filter((m) => m.skipped)
    .map((m) => ({ file: m.class, method: m.method, reason: m.skipped, statements: m.statements.map((s) => ({ line: s.line, raw: s.raw })) }));
  const otherStatements = methods
    .filter((m) => !m.skipped && m.statements.length)
    .map((m) => ({ file: m.class, method: m.method, statements: m.statements.map((s) => ({ line: s.line, what: s.what, reason: s.reason ?? null, raw: s.raw })) }));

  const index = {
    source: SOURCE_NOTE,
    traccarVersion: TRACCAR_VERSION,
    totals: { ...totals, structuredPercent: totals.cases ? Math.round((totals.structured / totals.cases) * 10000) / 100 : 0 },
    protocols: indexProtocols,
    skippedMethods,
    otherStatements,
    unmappedHandlers: unmapped.sort(),
    parseErrors,
  };
  files.set("index.json", JSON.stringify(index, null, 2) + "\n");
  return { files, totals: index.totals };
}

function traccarVersionOf(root: string): string | null {
  const r = spawnSync("git", ["-C", root, "describe", "--tags", "--exact-match"], { encoding: "utf8" });
  return r.status === 0 ? r.stdout.trim() : null;
}

export function resolveTraccarRoot(argv: string[]): string {
  const flag = argv.find((a) => a.startsWith("--traccar="));
  const root = flag ? flag.slice("--traccar=".length) : process.env.TRACCAR_SRC ?? join(FIXTURES_DIR, ".traccar");
  if (!existsSync(join(root, TEST_DIR))) {
    console.error(`Traccar sources not found at ${root}. Set TRACCAR_SRC, pass --traccar=<dir>, or run \`bun run fetch-traccar\`.`);
    process.exit(2);
  }
  return resolve(root);
}

if (import.meta.main) {
  const argv = process.argv.slice(2);
  const check = argv.includes("--check");
  const root = resolveTraccarRoot(argv);
  const tag = traccarVersionOf(root);
  if (tag && tag !== `v${TRACCAR_VERSION}`) {
    console.error(`Traccar checkout is at ${tag}, expected v${TRACCAR_VERSION}`);
    process.exit(2);
  }
  const { files, totals } = extract(root);

  const existing = existsSync(join(FIXTURES_DIR, "protocols"))
    ? readdirSync(join(FIXTURES_DIR, "protocols")).filter((f) => f.endsWith(".json")).map((f) => `protocols/${f}`)
    : [];
  if (check) {
    const diffs: string[] = [];
    for (const [p, content] of files) {
      const full = join(FIXTURES_DIR, p);
      if (!existsSync(full)) diffs.push(`missing ${p}`);
      else if (readFileSync(full, "utf8") !== content) diffs.push(`differs ${p}`);
    }
    for (const p of existing) if (!files.has(p)) diffs.push(`stale ${p}`);
    if (diffs.length) {
      console.error(`Fixtures are out of date (${diffs.length}):\n  ${diffs.slice(0, 50).join("\n  ")}`);
      console.error("Run `bun run extract` and commit the result.");
      process.exit(1);
    }
    console.log(`Fixtures up to date: ${files.size - 1} protocol files.`);
  } else {
    mkdirSync(join(FIXTURES_DIR, "protocols"), { recursive: true });
    for (const p of existing) if (!files.has(p)) rmSync(join(FIXTURES_DIR, p));
    for (const [p, content] of files) writeFileSync(join(FIXTURES_DIR, p), content);
    console.log(`Wrote ${files.size - 1} protocol files and index.json to ${relative(process.cwd(), FIXTURES_DIR) || "."}`);
  }
  console.log(
    `Totals: ${totals.protocols} protocols, ${totals.cases} cases ` +
    `(decoder ${totals.decoder}, frame ${totals.frame}, encoder ${totals.encoder}, frameEncoder ${totals.frameEncoder}), ` +
    `${totals.structured} fully structured (${totals.structuredPercent}%), ${totals.withUnparsed} with unparsed parts, ${totals.disabled} from @Disabled tests.`,
  );
}
