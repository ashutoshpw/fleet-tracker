// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2023 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { timingSafeEqual } from 'node:crypto';
import type { Attributes } from './json/attributes';
import type { Model } from './model/define';
import { Action, create } from './model/index';
import type { Storage } from './storage/index';

const PROXY_HEADERS = ['CF-Connecting-IP', 'X-Real-IP', 'X-Forwarded-For'];

/**
 * Address of a caller that came through the Rust server, which vouches for it with the shared secret. Null for any other
 * request.
 */
export function vouchedAddress(headers: Headers, secret: string | undefined): string | null {
  const given = headers.get('X-Fleet-Client-Secret');
  if (!secret || given === null) return null;
  const [a, b] = [Buffer.from(given), Buffer.from(secret)];
  return a.length === b.length && timingSafeEqual(a, b) ? headers.get('X-Fleet-Client-Address')?.slice(0, 48) ?? null : null;
}

/** Address of the caller, as reported by the proxy in front of the API. Vercel's own header cannot be forged there. */
export function remoteAddress(headers: Headers, fallback: string | null = null, onVercel = false): string | null {
  for (const header of onVercel ? ['X-Vercel-Forwarded-For'] : PROXY_HEADERS) {
    const value = headers.get(header);
    if (value) return value.split(',')[0]!.trim().slice(0, 48);
  }
  return fallback;
}

const objectType = (model: Model) => model.name.charAt(0).toLowerCase() + model.name.slice(1);

/** Two digits per part, in UTC. */
const minutes = (date: Date) => date.toISOString().slice(0, 16).replace('T', ' ');

/** Records what users do in tc_actions. */
export class AuditLog {
  constructor(private readonly storage: Storage, private readonly address: string | null) {}

  private async store(values: Partial<Action>): Promise<void> {
    await this.storage.addObject(Action, create(Action, { address: this.address, ...values }));
  }

  private object(actionType: string, userId: number, model: Model, objectId: number): Promise<void> {
    return this.store({ actionType, userId, objectType: objectType(model), objectId });
  }

  create = (userId: number, model: Model, id: number) => this.object('create', userId, model, id);
  edit = (userId: number, model: Model, id: number) => this.object('edit', userId, model, id);
  remove = (userId: number, model: Model, id: number) => this.object('remove', userId, model, id);

  private linkAction(
    actionType: string, userId: number, owner: Model, ownerId: number, property: Model, propertyId: number,
  ): Promise<void> {
    return this.store({
      actionType, userId, objectType: objectType(property), objectId: propertyId,
      attributes: { ownerType: objectType(owner), ownerId },
    });
  }

  link = (userId: number, owner: Model, ownerId: number, property: Model, propertyId: number) =>
    this.linkAction('link', userId, owner, ownerId, property, propertyId);

  unlink = (userId: number, owner: Model, ownerId: number, property: Model, propertyId: number) =>
    this.linkAction('unlink', userId, owner, ownerId, property, propertyId);

  login = (userId: number) => this.store({ actionType: 'login', userId });
  logout = (userId: number) => this.store({ actionType: 'logout', userId });
  failedLogin = () => this.store({ actionType: 'denied' });

  token = (userId: number, tokenId: bigint) =>
    this.store({ actionType: 'create', userId, objectType: 'token', objectId: tokenId });

  resetAccumulators = (userId: number, deviceId: number) =>
    this.store({ actionType: 'accumulators', userId, objectType: 'device', objectId: deviceId });

  command = (userId: number, groupId: number, deviceId: number) => this.store({
    actionType: 'command', userId, ...(groupId > 0
      ? { objectType: 'group', objectId: groupId } : { objectType: 'device', objectId: deviceId }),
  });

  report(
    userId: number, scheduled: boolean, report: string, from: Date, to: Date,
    deviceIds: readonly number[], groupIds: readonly number[],
  ): Promise<void> {
    const attributes: Attributes = {
      ...(scheduled ? { scheduled: true } : {}),
      type: report,
      from: minutes(from),
      to: minutes(to),
      devices: `[${deviceIds.join(', ')}]`,
      groups: `[${groupIds.join(', ')}]`,
    };
    return this.store({ actionType: 'report', userId, attributes });
  }
}
