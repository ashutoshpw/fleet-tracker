#!/usr/bin/env bun
import { readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { proxyHttp, proxyTcp, proxyUdp } from "./proxy";
import { readRecording, replay, type ReplayTarget } from "./replay";
import { keepPruning, retentionDays } from "./retention";
import { parseRoutes } from "./routes";
import { RecordingWriter } from "./writer";

const usage = `fleet-recorder

  record   Sits in front of a tracking server and records every device conversation.
           RECORDER_ROUTES="osmand=http:5055->traccar:5055,gt06=tcp:5023->traccar:5023"
           RECORDER_DIR=/recordings (default ./recordings)
           RECORDER_RETENTION_DAYS=14 (default 14; deletes older day files; 0 keeps everything)

  replay   Sends recordings to another server and compares its answers.
           replay <file-or-folder>... --host <host> [--port route=port]... [--default-port <port>]
                  [--http route=https://base]... [--timeout-ms 2000] [--quiet-ms 300] [--json]
`;

function files(paths: string[]): string[] {
  return paths.flatMap((p) =>
    statSync(p).isDirectory()
      ? readdirSync(p, { recursive: true })
          .map(String)
          .filter((f) => f.endsWith(".jsonl"))
          .sort()
          .map((f) => join(p, f))
      : [p],
  );
}

async function record() {
  const routes = parseRoutes(process.env.RECORDER_ROUTES ?? "");
  if (!routes.length) throw new Error("Set RECORDER_ROUTES, for example osmand=http:5055->traccar:5055");
  const dir = process.env.RECORDER_DIR ?? "recordings";
  const days = retentionDays(process.env.RECORDER_RETENTION_DAYS);
  const writer = new RecordingWriter(dir);
  const stops: (() => void)[] = [];
  if (days > 0) {
    stops.push(keepPruning(dir, days));
    console.log(`keeping ${days} days of recordings in ${dir}`);
  } else console.log(`keeping every recording in ${dir}`);
  for (const route of routes) {
    if (route.transport === "tcp") {
      const l = proxyTcp(route, writer);
      stops.push(() => l.stop(true));
    } else if (route.transport === "udp") {
      const l = await proxyUdp(route, writer);
      stops.push(() => l.close());
    } else {
      const s = proxyHttp(route, writer);
      stops.push(() => s.stop(true));
    }
    console.log(`recording ${route.name}: ${route.transport} :${route.listenPort} -> ${route.upstreamHost}:${route.upstreamPort}`);
  }
  const shutdown = () => {
    for (const stop of stops) stop();
    writer.close();
    process.exit(0);
  };
  process.on("SIGINT", shutdown);
  process.on("SIGTERM", shutdown);
}

async function replayCommand(args: string[]) {
  const inputs: string[] = [];
  const target: ReplayTarget = { host: "127.0.0.1", ports: {}, httpBase: {} };
  let json = false;
  for (let i = 0; i < args.length; i++) {
    const a = args[i]!;
    const next = () => {
      const v = args[++i];
      if (v === undefined) throw new Error(`${a} needs a value`);
      return v;
    };
    if (a === "--host") target.host = next();
    else if (a === "--port") {
      const [route, port] = next().split("=");
      target.ports[route!] = Number(port);
    } else if (a === "--default-port") target.defaultPort = Number(next());
    else if (a === "--http") {
      const v = next();
      const at = v.indexOf("=");
      target.httpBase![v.slice(0, at)] = v.slice(at + 1);
    } else if (a === "--timeout-ms") target.replyTimeoutMs = Number(next());
    else if (a === "--quiet-ms") target.quietMs = Number(next());
    else if (a === "--json") json = true;
    else inputs.push(a);
  }
  const events = readRecording(files(inputs));
  const results = await replay(events, target);
  const failed = results.filter((r) => !r.match);
  if (json) console.log(JSON.stringify({ total: results.length, failed: failed.length, results }, null, 2));
  else {
    for (const r of failed) console.log(`MISMATCH ${r.route} ${r.conn}: ${r.detail}`);
    console.log(`${results.length - failed.length} of ${results.length} conversations matched`);
  }
  process.exit(failed.length ? 1 : 0);
}

const [command, ...rest] = process.argv.slice(2);
if (command === "record") await record();
else if (command === "replay") await replayCommand(rest);
else {
  console.log(usage);
  process.exit(command ? 1 : 0);
}
