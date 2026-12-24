// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.

export function mediaUrl(uniqueId: string, filename: string): string;
export function mediaUrl(uniqueId: string, filename?: string | null): string | undefined;
export function mediaUrl(uniqueId: string, filename?: string | null): string | undefined {
  return filename
    ? `/api/media/${encodeURIComponent(uniqueId)}/${encodeURIComponent(filename)}`
    : undefined;
}
