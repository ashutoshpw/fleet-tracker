#!/usr/bin/env bun
// Checks golden outputs (what Traccar's decoders actually produced, see
// golden/java) against the fixture expectations, the same way ProtocolTest
// asserts them. A pass for every case means the extracted expectations are
// faithful to Traccar's tests. It doubles as a reference for how a Fleet
// decoder's output should be checked against the fixtures.
//
//   bun run check-golden [--golden=<dir>]   (default: golden/)

import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join, resolve } from "node:path";
import type { FixtureCase, Input, PositionCheck } from "./interpret";

const DIR = resolve(import.meta.dir, "..");
const VOLATILE = new Set(["<volatile>", "<now-relative>"]);
const DELTA = 0.00001;

// Java class simple name (golden attributeTypes) -> fixture jtype
const JAVA_TYPE: Record<string, string> = {
  String: "string", Character: "char", Byte: "byte", Short: "short", Integer: "int", Long: "long",
  Float: "float", Double: "double", Boolean: "boolean",
};
const NUMBER_CLASSES = new Set(["Byte", "Short", "Integer", "Long", "Float", "Double", "BigDecimal", "BigInteger", "AtomicInteger", "AtomicLong"]);
const NUMBER_KEYS = ["index", "hdop", "vdop", "pdop", "sat", "satVisible", "rssi", "odometer", "rpm", "fuel", "fuelUsed", "power", "battery", "steps", "hours"];
const BOOLEAN_KEYS = ["charge", "ignition", "motion", "archive", "roaming"];
const STRING_KEYS = ["driverUniqueId", "result"];

type Json = any;

function timeMs(v: unknown): number | null {
  if (typeof v !== "string") return null;
  if (VOLATILE.has(v)) return Date.now();
  const t = Date.parse(v);
  return Number.isNaN(t) ? null : t;
}

function num(v: unknown): number {
  return typeof v === "number" ? v : NaN;
}

function checkPosition(exp: PositionCheck, actual: Json, path: string, errors: string[]): void {
  const fail = (m: string) => errors.push(`${path}: ${m}`);
  const attrs: Record<string, unknown> = actual.attributes ?? {};
  const types: Record<string, string> = actual.attributeTypes ?? {};
  if (exp.checks === "all") {
    const fix = timeMs(actual.fixTime);
    if (fix === null) fail("fixTime missing");
    else {
      if (!(fix > 915148800000)) fail("year > 1999");
      if (!(fix < Date.now() + 25 * 3600000)) fail("time < +25 h");
    }
    const lat = num(actual.latitude), lon = num(actual.longitude), alt = num(actual.altitude);
    const speed = num(actual.speed), course = num(actual.course);
    if (!(lat >= -90 && lat <= 90)) fail(`latitude ${actual.latitude}`);
    if (!(lon >= -180 && lon <= 180)) fail(`longitude ${actual.longitude}`);
    if (!(alt >= -12262 && alt <= 18000)) fail(`altitude ${actual.altitude}`);
    if (!(speed >= 0 && speed <= 869)) fail(`speed ${actual.speed}`);
    if (!(course >= 0 && course <= 360)) fail(`course ${actual.course}`);
    if (actual.protocol == null) fail("protocol is null");
    if (!(num(actual.deviceId) > 0)) fail("deviceId > 0");
  }
  if (exp.checks !== "none") {
    if (exp.checks === "attributes" && Object.keys(attrs).length === 0) fail("no attributes");
    for (const k of NUMBER_KEYS) if (k in attrs && !NUMBER_CLASSES.has(types[k])) fail(`${k} is ${types[k]}, not a Number`);
    for (const k of BOOLEAN_KEYS) if (k in attrs && types[k] !== "Boolean") fail(`${k} is ${types[k]}, not Boolean`);
    for (const k of STRING_KEYS) if (k in attrs && types[k] !== "String") fail(`${k} is ${types[k]}, not String`);
    if ("batteryLevel" in attrs) {
      const b = Math.trunc(num(attrs.batteryLevel));
      if (!(b >= 0 && b <= 100)) fail(`batteryLevel ${attrs.batteryLevel}`);
    }
    for (const t of actual.network?.cellTowers ?? []) {
      const ok = (v: unknown, lo: number, hi: number) => typeof v === "number" && v >= lo && v <= hi;
      if (!ok(t.mobileCountryCode, 0, 999)) fail(`mcc ${t.mobileCountryCode}`);
      if (!ok(t.mobileNetworkCode, 0, 999)) fail(`mnc ${t.mobileNetworkCode}`);
      if (!ok(t.locationAreaCode, 1, 65535)) fail(`lac ${t.locationAreaCode}`);
      if (!ok(t.cellId, 0, 268435455)) fail(`cid ${t.cellId}`);
    }
    for (const w of actual.network?.wifiAccessPoints ?? []) {
      if (!/^[0-9a-fA-F]{2}(:[0-9a-fA-F]{2}){5}$/.test(String(w.macAddress))) fail(`mac ${w.macAddress}`);
    }
  }
  if (exp.location) {
    const l = exp.location;
    if (timeMs(actual.fixTime) !== l.fixTimeMs) fail(`fixTime ${actual.fixTime} != ${l.fixTime}`);
    if (actual.valid !== l.valid) fail(`valid ${actual.valid} != ${l.valid}`);
    if (!(Math.abs(num(actual.latitude) - l.latitude) <= DELTA)) fail(`latitude ${actual.latitude} != ${l.latitude}`);
    if (!(Math.abs(num(actual.longitude) - l.longitude) <= DELTA)) fail(`longitude ${actual.longitude} != ${l.longitude}`);
  }
  for (const k of ["speed", "course", "altitude", "accuracy"] as const) {
    if (exp[k] !== undefined && !(Math.abs(num(actual[k]) - exp[k]!) <= DELTA)) fail(`${k} ${actual[k]} != ${exp[k]}`);
  }
  if (exp.deviceTime && timeMs(actual.deviceTime) !== exp.deviceTime.timeMs) fail(`deviceTime ${actual.deviceTime} != ${exp.deviceTime.time}`);
  if (exp.outdated !== undefined && actual.outdated !== exp.outdated) fail(`outdated ${actual.outdated} != ${exp.outdated}`);
  for (const a of exp.attributes ?? []) {
    const has = a.key in attrs && attrs[a.key] !== null;
    if (a.type === "null") {
      if (has) fail(`attribute ${a.key} should be absent, is ${JSON.stringify(attrs[a.key])}`);
      continue;
    }
    if (!has) { fail(`attribute ${a.key} missing (expected ${JSON.stringify(a.value)} ${a.type})`); continue; }
    const actualType = JAVA_TYPE[types[a.key]] ?? types[a.key];
    if (actualType !== a.type) fail(`attribute ${a.key} type ${actualType} != ${a.type}`);
    const av = attrs[a.key];
    const equal = a.type === "long" && typeof a.value === "string" ? String(av) === a.value : av === a.value;
    if (!equal) fail(`attribute ${a.key} = ${JSON.stringify(av)} != ${JSON.stringify(a.value)}`);
  }
  if (exp.network) {
    const n = actual.network;
    if (!n) { fail("network is null"); return; }
    const towers: Json[] = n.cellTowers ?? [];
    const aps: Json[] = n.wifiAccessPoints ?? [];
    const cellFields: [keyof NonNullable<PositionCheck["network"]>["cells"][number], string][] = [
      ["mcc", "mobileCountryCode"], ["mnc", "mobileNetworkCode"], ["lac", "locationAreaCode"], ["cid", "cellId"], ["signal", "signalStrength"],
    ];
    if (exp.network.mode === "equals") {
      // Network.equals: home MCC/MNC, radioType ("gsm" by default), carrier, and the tower and
      // access point sets (null when the expected list is empty; set equality, order-insensitive).
      const key = (t: Json) => JSON.stringify([t.radioType ?? null, t.cellId ?? null, t.locationAreaCode ?? null, t.mobileCountryCode ?? null, t.mobileNetworkCode ?? null, t.signalStrength ?? null]);
      const want = exp.network.cells.map((c) => JSON.stringify([null, c.cid ?? null, c.lac ?? null, c.mcc ?? null, c.mnc ?? null, c.signal ?? null]));
      if (want.length === 0 ? n.cellTowers != null : JSON.stringify(towers.map(key).sort()) !== JSON.stringify(want.sort())) {
        fail(`cellTowers ${JSON.stringify(n.cellTowers)} != ${JSON.stringify(exp.network.cells)}`);
      }
      const wantWifi = exp.network.wifi.map((w) => JSON.stringify([w.mac ?? null, w.signal ?? null, null]));
      const wifiKey = (w: Json) => JSON.stringify([w.macAddress ?? null, w.signalStrength ?? null, w.channel ?? null]);
      if (wantWifi.length === 0 ? n.wifiAccessPoints != null : JSON.stringify(aps.map(wifiKey).sort()) !== JSON.stringify(wantWifi.sort())) {
        fail(`wifiAccessPoints ${JSON.stringify(n.wifiAccessPoints)} != ${JSON.stringify(exp.network.wifi)}`);
      }
      if ((n.radioType ?? null) !== "gsm") fail(`network.radioType ${n.radioType} != gsm`);
      for (const f of ["homeMobileCountryCode", "homeMobileNetworkCode", "carrier"]) if ((n[f] ?? null) !== null) fail(`network.${f} should be null`);
    } else {
      if (exp.network.cells.length) {
        if (towers.length !== exp.network.cells.length) fail(`cellTowers.count ${towers.length} != ${exp.network.cells.length}`);
        exp.network.cells.forEach((c, i) => {
          for (const [k, j] of cellFields) if (c[k] !== undefined && towers[i]?.[j] !== c[k]) fail(`cellTowers[${i}].${j} ${towers[i]?.[j]} != ${c[k]}`);
        });
      }
      if (exp.network.wifi.length) {
        if (aps.length !== exp.network.wifi.length) fail(`wifiAccessPoints.count ${aps.length} != ${exp.network.wifi.length}`);
        exp.network.wifi.forEach((w, i) => {
          if (w.mac !== undefined && aps[i]?.macAddress !== w.mac) fail(`wifiAccessPoints[${i}].macAddress ${aps[i]?.macAddress} != ${w.mac}`);
          if (w.signal !== undefined && aps[i]?.signalStrength !== w.signal) fail(`wifiAccessPoints[${i}].signalStrength ${aps[i]?.signalStrength} != ${w.signal}`);
        });
      }
    }
  }
}

function expectedMessage(i: Input): { hex?: string; text?: string } {
  if (i.type === "binary" || i.type === "buffer") return { hex: i.hex };
  if (i.type === "text") return { text: i.text };
  return {};
}

export function checkCase(c: FixtureCase, g: Json): string[] {
  const errors: string[] = [];
  const where = `${c.source.file.split("/").pop()}:${c.source.line}`;
  if (g.error) return [`${where}: Traccar threw ${g.error.class}: ${g.error.message}`];
  const r = g.result;
  if (c.kind === "decoder") {
    const positions: Json[] = r.positions ?? [];
    if (positions.length !== c.expect.count) errors.push(`${where}: positions.count ${positions.length} != ${c.expect.count}`);
    else c.expect.positions!.forEach((p, i) => checkPosition(p, positions[i], `${where} position[${i}]`, errors));
    if (r.other) errors.push(`${where}: decoder returned ${r.other}`);
  } else {
    const actual: Json[] = r.frames ?? r.messages ?? [];
    const expected = c.expect.frames ?? c.expect.messages ?? [];
    if (actual.length !== expected.length) errors.push(`${where}: count ${actual.length} != ${expected.length}`);
    else expected.forEach((e, i) => {
      const want = expectedMessage(e);
      if (want.hex !== undefined && actual[i].hex !== want.hex) errors.push(`${where}: [${i}] ${actual[i].hex ?? JSON.stringify(actual[i])} != ${want.hex}`);
      if (want.text !== undefined && actual[i].text !== want.text) errors.push(`${where}: [${i}] ${JSON.stringify(actual[i].text ?? actual[i])} != ${JSON.stringify(want.text)}`);
    });
  }
  return errors;
}

if (import.meta.main) {
  const flag = process.argv.find((a) => a.startsWith("--golden="));
  const goldenDir = flag ? resolve(flag.slice(9)) : join(DIR, "golden");
  const files = existsSync(goldenDir) ? readdirSync(goldenDir).filter((f) => f.endsWith(".json")).sort() : [];
  if (!files.length) {
    console.log(`No golden files in ${goldenDir}; nothing to check.`);
    process.exit(0);
  }
  let passed = 0, failed = 0, skipped = 0, disabledFailures = 0;
  const report: string[] = [];
  for (const f of files) {
    const golden = JSON.parse(readFileSync(join(goldenDir, f), "utf8"));
    const fixture = JSON.parse(readFileSync(join(DIR, "protocols", f), "utf8"));
    if (golden.cases.length !== fixture.cases.length) {
      report.push(`${f}: ${golden.cases.length} golden cases for ${fixture.cases.length} fixture cases`);
      failed++;
      continue;
    }
    fixture.cases.forEach((c: FixtureCase, i: number) => {
      const g = golden.cases[i];
      if (g.skipped) { skipped++; report.push(`${f} #${i}: skipped by dumper: ${g.skipped}`); return; }
      const errors = checkCase(c, g);
      if (!errors.length) passed++;
      else if (c.test.disabled) disabledFailures++;
      else { failed++; report.push(...errors.map((e) => `${f} #${i} ${e}`)); }
    });
  }
  if (report.length) console.log(report.slice(0, 200).join("\n"));
  console.log(`Golden check: ${passed} passed, ${failed} failed, ${skipped} skipped, ${disabledFailures} failing in @Disabled tests (ignored).`);
  process.exit(failed ? 1 : 0);
}
