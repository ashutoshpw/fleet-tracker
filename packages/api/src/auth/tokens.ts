// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { randomBytes } from 'node:crypto';
import { ApiException, SecurityException } from '../errors';
import { parseJson } from '../json/parser';
import { writeDate } from '../json/writer';
import { RevokedToken } from '../model/index';
import type { Storage } from '../storage/index';
import type { CryptoManager } from './crypto';
import { hashSecret } from './sessions';

export type TokenPurpose = 'access' | 'password' | 'notifications';

const PURPOSES: Record<string, TokenPurpose> = { a: 'access', p: 'password', n: 'notifications' };
const PURPOSE_CODES: Record<TokenPurpose, string> = { access: 'a', password: 'p', notifications: 'n' };
const DEFAULT_EXPIRATION_MILLIS = 7 * 86_400_000;

export interface TokenData {
  /** A random 63-bit number. */
  id: bigint;
  userId: number;
  expiration: Date;
  purpose: TokenPurpose;
  /** Hash of the address that a link was mailed to. Traccar's tokens don't have it. */
  emailHash: string | null;
}

/** Issues and reads Traccar's signed tokens. */
export class TokenManager {
  constructor(private readonly crypto: CryptoManager) {}

  /** Loads the signing key. Has to happen before a request's transaction starts. */
  async ready(): Promise<void> {
    await this.crypto.load();
  }

  /** `email` is for links that prove an address: whoever has the token got it there. */
  async generate(
    userId: number, expiration: Date | null, purpose: TokenPurpose, email: string | null = null,
  ): Promise<string> {
    const id = randomBytes(8).readBigUInt64BE() & 0x7fff_ffff_ffff_ffffn;
    const end = expiration ?? new Date(Date.now() + DEFAULT_EXPIRATION_MILLIS);
    const data = `{"i":${id},"u":${userId},"e":${writeDate(end)},"p":"${PURPOSE_CODES[purpose]}"${
      email === null ? '' : `,"m":"${hashSecret(email)}"`}}`;
    return Buffer.from(await this.crypto.sign(Buffer.from(data))).toString('base64url');
  }

  /** Reads a token without checking its expiration. */
  async decode(token: string | null): Promise<TokenData> {
    if (token === null) {
      throw new ApiException('java.lang.NullPointerException',
        'Cannot load from byte/boolean array because "data" is null');
    }
    const data = await this.crypto.verify(Buffer.from(token, 'base64'));
    const value = parseJson(Buffer.from(data).toString('utf8')) as Record<string, unknown>;
    return {
      id: BigInt((value.i ?? 0) as number | bigint),
      userId: Number(value.u ?? 0),
      expiration: new Date(value.e as string | number),
      purpose: PURPOSES[String(value.p)] ?? 'access',
      emailHash: typeof value.m === 'string' ? value.m : null,
    };
  }

  /** Checks a token for a purpose. Revoked tokens belong to any tenant, so storage must be in system mode. */
  async verify(storage: Storage, token: string | null, purpose: TokenPurpose): Promise<TokenData> {
    const data = await this.decode(token);
    if (data.purpose !== 'access' && data.purpose !== purpose) {
      throw new SecurityException('Invalid token purpose');
    }
    if (!(data.expiration.getTime() >= Date.now())) {
      throw new SecurityException('Token has expired');
    }
    await this.checkRevoked(storage, data.id);
    return data;
  }

  async checkRevoked(storage: Storage, tokenId: bigint | number): Promise<void> {
    if (await storage.getById(RevokedToken, tokenId)) {
      throw new SecurityException('Token has been revoked');
    }
  }
}
