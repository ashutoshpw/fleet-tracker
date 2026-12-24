#!/usr/bin/env bun
// Validates every protocols/*.json against schema/fixture.schema.json plus
// invariants the schema can't express (counts, ordering, sessions, index.json
// totals, canonical formatting).

import { readFileSync, readdirSync } from "node:fs";
import { join, resolve } from "node:path";
import Ajv2020 from "ajv/dist/2020";

const DIR = resolve(import.meta.dir, "..");

export function validateAll(): string[] {
  const schema = JSON.parse(readFileSync(join(DIR, "schema/fixture.schema.json"), "utf8"));
  const ajv = new Ajv2020({ allErrors: true, strict: true, strictRequired: false, allowUnionTypes: true });
  const validate = ajv.compile<any>(schema);
  const errors: string[] = [];
  const files = readdirSync(join(DIR, "protocols")).filter((f) => f.endsWith(".json")).sort();
  const index = JSON.parse(readFileSync(join(DIR, "index.json"), "utf8"));
  let totalCases = 0;
  let totalStructured = 0;

  for (const f of files) {
    const path = `protocols/${f}`;
    const text = readFileSync(join(DIR, path), "utf8");
    const doc: any = JSON.parse(text);
    if (JSON.stringify(doc, null, 2) + "\n" !== text) errors.push(`${path}: not in canonical formatting`);
    if (!validate(doc)) {
      for (const e of (validate.errors ?? []).slice(0, 10)) errors.push(`${path}: ${e.instancePath} ${e.message} ${JSON.stringify(e.params)}`);
      continue;
    }
    if (`${doc.protocol}.json` !== f) errors.push(`${path}: protocol name ${doc.protocol} doesn't match file name`);
    const steps = new Map<string, number>();
    doc.cases.forEach((c: any, i: number) => {
      const where = `${path} case ${i} (${c.source.file.split("/").pop()}:${c.source.line})`;
      if (c.index !== i) errors.push(`${where}: index ${c.index}, expected ${i}`);
      const list = c.expect.positions ?? c.expect.frames ?? c.expect.messages ?? [];
      if (c.expect.count !== list.length) errors.push(`${where}: count ${c.expect.count} != ${list.length}`);
      if (c.kind === "decoder") {
        const want = list.length === 0 ? "null" : list.length === 1 ? "position" : "positions";
        if (c.verify !== want) errors.push(`${where}: verify ${c.verify}, expected ${want}`);
      }
      const prev = steps.get(c.handler.session) ?? 0;
      if (c.handler.step !== prev + 1) errors.push(`${where}: session ${c.handler.session} step ${c.handler.step} after ${prev}`);
      steps.set(c.handler.session, c.handler.step);
      if (!doc.testFiles.includes(c.source.file)) errors.push(`${where}: source file not listed in testFiles`);
      if (!(c.handler.class in doc.handlers)) errors.push(`${where}: handler ${c.handler.class} not listed in handlers`);
    });
    const structured = doc.cases.filter((c: any) => !c.unparsed).length;
    totalCases += doc.cases.length;
    totalStructured += structured;
    const entry = index.protocols?.[doc.protocol];
    if (!entry) errors.push(`index.json: missing protocol ${doc.protocol}`);
    else {
      if (entry.cases !== doc.cases.length) errors.push(`index.json: ${doc.protocol} cases ${entry.cases} != ${doc.cases.length}`);
      if (entry.structured !== structured) errors.push(`index.json: ${doc.protocol} structured ${entry.structured} != ${structured}`);
    }
  }
  if (index.totals.protocols !== files.length) errors.push(`index.json: totals.protocols ${index.totals.protocols} != ${files.length}`);
  if (index.totals.cases !== totalCases) errors.push(`index.json: totals.cases ${index.totals.cases} != ${totalCases}`);
  if (index.totals.structured !== totalStructured) errors.push(`index.json: totals.structured ${index.totals.structured} != ${totalStructured}`);
  for (const p of Object.keys(index.protocols)) if (!files.includes(`${p}.json`)) errors.push(`index.json: lists ${p} but protocols/${p}.json is missing`);
  return errors;
}

if (import.meta.main) {
  const errors = validateAll();
  if (errors.length) {
    console.error(`${errors.length} validation error(s):\n  ${errors.slice(0, 100).join("\n  ")}`);
    process.exit(1);
  }
  const index = JSON.parse(readFileSync(join(DIR, "index.json"), "utf8"));
  console.log(`Valid: ${index.totals.protocols} protocol files, ${index.totals.cases} cases.`);
}
