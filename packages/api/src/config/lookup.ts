// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 - 2025 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import type { Attributes } from '../json/attributes';
import { MAX_GROUP_DEPTH } from '../storage/query';
import { type Config, parseBoolean, parseDouble, parseInteger } from './config';
import type { ConfigKey } from './key';

export interface LookupSource {
  /** Device whose settings are wanted. */
  device: { groupId: number; attributes: Attributes };
  group(id: number): Promise<{ groupId: number; attributes: Attributes } | null>;
  server(): Promise<{ attributes: Attributes }>;
  config: Config;
}

function convert<T>(key: ConfigKey<T>, value: unknown): T {
  switch (key.kind) {
    case 'boolean':
      return (typeof value === 'string' ? parseBoolean(value) : value) as T;
    case 'integer':
    case 'long':
      return (typeof value === 'string' ? parseInteger(value) : Math.trunc(Number(value))) as T;
    case 'double':
      return (typeof value === 'string' ? parseDouble(value) : Number(value)) as T;
    default:
      return value as T;
  }
}

/** Looks a setting up on the device, its groups, the server and the configuration, in that order. */
export async function lookupAttribute<T, D extends T | undefined>(
  source: LookupSource, key: ConfigKey<T, D>,
): Promise<T | D> {
  let result: unknown = source.device.attributes[key.key];
  let groupId = source.device.groupId;
  for (let depth = 0; result == null && groupId > 0 && depth < MAX_GROUP_DEPTH; depth += 1) {
    const group = await source.group(groupId);
    result = group?.attributes[key.key];
    groupId = group?.groupId ?? 0;
  }
  if (result == null && key.types.includes('SERVER')) {
    result = (await source.server()).attributes[key.key];
  }
  if (result == null && key.types.includes('CONFIG')) {
    result = source.config.raw(key.key);
  }
  return result == null ? key.defaultValue : convert(key, result);
}
