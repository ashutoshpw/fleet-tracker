import type { Entity, Fields, Model } from './model/define';
import { writeEntities, writeEntity } from './model/define';
import { writeValue } from './json/writer';
import { JSON_TYPE } from './route';

/** Answers with JSON text that is already written. */
export function jsonText(text: string, status = 200): Response {
  return new Response(text, { status, headers: { 'Content-Type': JSON_TYPE } });
}

/** Answers with plain values. Use entity() or entities() for models, which know their number types. */
export const json = (value: unknown, status = 200): Response => jsonText(writeValue(value), status);

export const entity = <F extends Fields>(model: Model<F>, value: Entity<F>, status = 200): Response =>
  jsonText(writeEntity(model, value), status);

export const entities = <F extends Fields>(model: Model<F>, values: readonly Entity<F>[], status = 200): Response =>
  jsonText(writeEntities(model, values), status);

export const noContent = (): Response => new Response(null, { status: 204 });

export const empty = (status = 200): Response => new Response(null, { status });

export const redirect = (location: string): Response =>
  new Response(null, { status: 303, headers: { Location: location } });

export function file(body: string | Uint8Array<ArrayBuffer> | ReadableStream<Uint8Array>, type: string, filename?: string): Response {
  const headers: Record<string, string> = { 'Content-Type': type };
  if (filename) headers['Content-Disposition'] = `attachment; filename=${filename}`;
  return new Response(body, { headers });
}
