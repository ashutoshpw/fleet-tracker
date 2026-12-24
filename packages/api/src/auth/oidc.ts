// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2025 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript, codes are kept in the database.
import { schema, type Transaction } from '@fleet/db';
import { eq, lt } from 'drizzle-orm';
import { createHash, randomBytes, sign } from 'node:crypto';
import type { Config } from '../config/index';
import type { User } from '../model/index';
import type { CryptoManager } from './crypto';
import { hashSecret } from './sessions';

const CODE_LIFETIME_MILLIS = 5 * 60_000;

export interface AuthorizationCode {
  userId: number;
  clientId: string;
  redirectUri: string;
  scope: string;
  nonce: string | null;
  codeChallenge: string | null;
  codeChallengeMethod: string | null;
}

function verifyChallenge(data: AuthorizationCode, verifier: string | null): boolean {
  if (data.codeChallenge === null) return true;
  if (verifier === null) return false;
  if ((data.codeChallengeMethod ?? 'plain').toUpperCase() === 'S256') {
    return createHash('sha256').update(verifier).digest('base64url') === data.codeChallenge;
  }
  return verifier === data.codeChallenge;
}

export const parseScopes = (scope: string): Set<string> => new Set(scope.split(/\s+/).filter(Boolean));

/** Fleet as an OpenID provider for other applications. Database access needs system mode. */
export class OidcSessionManager {
  constructor(private readonly config: Config, private readonly crypto: CryptoManager) {}

  get issuer(): string {
    return `${this.config.webUrl}/api/oidc`;
  }

  async issueCode(tx: Transaction, tenantId: number, data: AuthorizationCode): Promise<string> {
    const code = randomBytes(32).toString('base64url');
    const { userId, ...attributes } = data;
    await tx.delete(schema.oidcCodes).where(lt(schema.oidcCodes.expiresAt, new Date()));
    await tx.insert(schema.oidcCodes).values({
      codeHash: hashSecret(code), tenantId, userId, attributes,
      expiresAt: new Date(Date.now() + CODE_LIFETIME_MILLIS),
    });
    return code;
  }

  /** Returns the data of a code once, or null when something about the request does not match. */
  async consumeCode(
    tx: Transaction, code: string, clientId: string | null, redirectUri: string | null, verifier: string | null,
  ): Promise<AuthorizationCode | null> {
    const [row] = await tx.delete(schema.oidcCodes).where(eq(schema.oidcCodes.codeHash, hashSecret(code))).returning();
    if (!row || row.expiresAt.getTime() < Date.now()) return null;
    const data = { ...row.attributes, userId: row.userId } as unknown as AuthorizationCode;
    if (data.clientId !== clientId || data.redirectUri !== redirectUri || !verifyChallenge(data, verifier)) {
      return null;
    }
    return data;
  }

  private async publicJwk() {
    const { publicKey } = await this.crypto.load();
    const { x, y } = publicKey.export({ format: 'jwk' });
    const kid = createHash('sha256').update(JSON.stringify({ crv: 'P-256', kty: 'EC', x, y })).digest('base64url');
    return { kty: 'EC', use: 'sig', crv: 'P-256', kid, x, y, alg: 'ES256' };
  }

  async jwks(): Promise<{ keys: Record<string, unknown>[] }> {
    return { keys: [await this.publicJwk()] };
  }

  async createIdToken(data: AuthorizationCode, expiration: Date, user: User): Promise<string> {
    const { privateKey } = await this.crypto.load();
    const scopes = parseScopes(data.scope);
    const header = { kid: (await this.publicJwk()).kid, typ: 'JWT', alg: 'ES256' };
    const claims = {
      iss: this.issuer,
      sub: String(data.userId),
      aud: data.clientId,
      exp: Math.floor(expiration.getTime() / 1000),
      iat: Math.floor(Date.now() / 1000),
      ...(data.nonce !== null ? { nonce: data.nonce } : {}),
      ...(scopes.has('email') || scopes.has('profile') ? { email: user.email, name: user.name } : {}),
    };
    const content = [header, claims].map((part) => Buffer.from(JSON.stringify(part)).toString('base64url')).join('.');
    const signature = sign('sha256', Buffer.from(content), { key: privateKey, dsaEncoding: 'ieee-p1363' });
    return `${content}.${signature.toString('base64url')}`;
  }
}
