import { closeSync, mkdirSync, openSync, writeSync } from "node:fs";
import { join } from "node:path";
import type { RecordedEvent } from "./format";

/** Appends events to <dir>/<route>/<UTC date>.jsonl, starting a new file each day. */
export class RecordingWriter {
  private files = new Map<string, { day: string; fd: number }>();

  constructor(private readonly dir: string) {}

  write(event: RecordedEvent) {
    const day = new Date(event.ts).toISOString().slice(0, 10);
    let file = this.files.get(event.route);
    if (!file || file.day !== day) {
      if (file) closeSync(file.fd);
      const folder = join(this.dir, event.route);
      mkdirSync(folder, { recursive: true });
      file = { day, fd: openSync(join(folder, `${day}.jsonl`), "a") };
      this.files.set(event.route, file);
    }
    writeSync(file.fd, `${JSON.stringify(event)}\n`);
  }

  close() {
    for (const { fd } of this.files.values()) closeSync(fd);
    this.files.clear();
  }
}
