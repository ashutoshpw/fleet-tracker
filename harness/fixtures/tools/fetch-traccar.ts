#!/usr/bin/env bun
// Shallow-clones Traccar at the pinned tag into harness/fixtures/.traccar
// (gitignored), the default source location for `bun run extract`.

import { existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { spawnSync } from "node:child_process";
import { TRACCAR_VERSION } from "./extract";

const dest = join(resolve(import.meta.dir, ".."), ".traccar");
if (existsSync(dest)) {
  console.log(`${dest} already exists; remove it to fetch again.`);
  process.exit(0);
}
const r = spawnSync(
  "git",
  ["clone", "--depth", "1", "--branch", `v${TRACCAR_VERSION}`, "https://github.com/traccar/traccar.git", dest],
  { stdio: "inherit" },
);
process.exit(r.status ?? 1);
