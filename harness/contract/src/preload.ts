import { afterAll } from "bun:test";
import { join } from "node:path";
import { config } from "./config";
import { coverage } from "./coverage";

// A hook registered in a preload file runs once, after every test file.
afterAll(() => {
  const report = coverage.write(join(import.meta.dir, "..", "reports"), config.target);
  console.log(`Contract coverage on ${config.target}: ${report.covered} of ${report.total} spec operations`);
  if (report.unknownRequests.length) console.log(`Requests with no spec operation: ${report.unknownRequests.join(", ")}`);
});
