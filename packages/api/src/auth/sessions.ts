import { schema, type Transaction } from '@fleet/db';
import type { SessionAttributes } from '@fleet/db/schema';
import { and, eq, gt, sql } from 'drizzle-orm';
import { createHash, randomBytes } from 'node:crypto';
import { type Config, Keys } from '../config/index';
import { SERVICE_ACCOUNT_ID } from '../permissions';

export const SESSION_COOKIE = 'JSESSIONID';
/** Traccar keeps sessions until a restart when no timeout is set. */
const DEFAULT_TIMEOUT_SECONDS = 30 * 86_400;
/** How stale the stored expiration may get before a request extends it. */
const EXTEND_AFTER_MILLIS = 3_600_000;
const STATE_TIMEOUT_MILLIS = 15 * 60_000;

export interface Session {
  idHash: string;
  userId: number | null;
  tenantId: number | null;
  expiresAt: Date;
  attributes: SessionAttributes;
}

export interface SignIn {
  userId: number;
  tenantId: number;
  /** From the token that opened the session. */
  expiration?: Date | null;
  tokenId?: bigint | null;
}

export const hashSecret = (value: string): string => createHash('sha256').update(value).digest('hex');

export function readCookie(header: string | null, name: string): string | null {
  for (const part of header?.split(';') ?? []) {
    const index = part.indexOf('=');
    if (part.slice(0, index).trim() === name) {
      return part.slice(index + 1).trim() || null;
    }
  }
  return null;
}

function hostOf(origin: string): string | null {
  try {
    return new URL(origin).hostname.toLowerCase();
  } catch {
    return null;
  }
}

/** The web session of one request, stored in fleet_sessions. Reads and writes need system mode. */
export class SessionManager {
  private current: Session | null = null;
  /** Set-Cookie headers for the response. */
  readonly cookies: string[] = [];

  constructor(
    private readonly tx: Transaction,
    private readonly config: Config,
    private readonly headers: Headers,
    private readonly remoteAddress: string | null,
  ) {}

  private get timeoutMillis(): number {
    return (this.config.number(Keys.WEB_SESSION_TIMEOUT) || DEFAULT_TIMEOUT_SECONDS) * 1000;
  }

  get session(): Session | null {
    return this.current;
  }

  async load(): Promise<Session | null> {
    const id = readCookie(this.headers.get('Cookie'), SESSION_COOKIE);
    if (!id) return null;
    const [row] = await this.tx.select().from(schema.sessions)
      .where(and(eq(schema.sessions.idHash, hashSecret(id)), gt(schema.sessions.expiresAt, new Date())));
    this.current = row ?? null;
    return this.current;
  }

  /** Whether this request may use the session: from the origin that signed in, or from the same host. */
  isOriginValid(): boolean {
    if (!this.current) return false;
    const origin = this.headers.get('Origin');
    if (origin === null) return true;
    if (this.current.attributes.origin !== undefined) {
      return this.current.attributes.origin === origin;
    }
    const host = this.headers.get('Host');
    const originHost = hostOf(origin);
    return originHost !== null && host !== null && originHost === hostOf(`http://${host}`);
  }

  /** Moves the expiration forward while the session is in use. */
  async extend(): Promise<void> {
    if (!this.current) return;
    const expiresAt = new Date(Date.now() + this.timeoutMillis);
    if (expiresAt.getTime() - this.current.expiresAt.getTime() > Math.min(EXTEND_AFTER_MILLIS, this.timeoutMillis / 10)) {
      await this.tx.update(schema.sessions).set({ expiresAt })
        .where(eq(schema.sessions.idHash, this.current.idHash));
    }
  }

  async invalidate(): Promise<void> {
    if (this.current) {
      await this.tx.delete(schema.sessions).where(eq(schema.sessions.idHash, this.current.idHash));
      this.current = null;
    }
  }

  /** Starts a new session, so that an id known before signing in is worth nothing afterwards. */
  async signIn(user: SignIn): Promise<void> {
    await this.invalidate();
    const attributes: SessionAttributes = {};
    const origin = this.headers.get('Origin');
    if (origin !== null) attributes.origin = origin;
    if (user.expiration) attributes.expiration = user.expiration.toISOString();
    if (user.tokenId != null) attributes.tokenId = user.tokenId.toString();
    if (user.userId === SERVICE_ACCOUNT_ID) {
      // Not a row in tc_users.
      await this.create(null, null, { ...attributes, serviceAccount: true }, this.timeoutMillis);
    } else {
      await this.create(user.userId, user.tenantId, attributes, this.timeoutMillis);
    }
  }

  /** Remembers the state of an OpenID sign-in that has just begun. */
  async setOpenIdState(state: string): Promise<void> {
    if (this.current) {
      const attributes = { ...this.current.attributes, openidState: state };
      await this.tx.update(schema.sessions).set({ attributes }).where(eq(schema.sessions.idHash, this.current.idHash));
      return;
    }
    await this.create(null, null, { openidState: state }, STATE_TIMEOUT_MILLIS);
  }

  /** Returns the remembered state and forgets it. */
  async takeOpenIdState(): Promise<string | null> {
    const state = this.current?.attributes.openidState;
    if (!this.current || state === undefined) return null;
    const { openidState: _, ...attributes } = this.current.attributes;
    this.current.attributes = attributes;
    await this.tx.update(schema.sessions).set({ attributes }).where(eq(schema.sessions.idHash, this.current.idHash));
    return state;
  }

  private async create(
    userId: number | null, tenantId: number | null, attributes: SessionAttributes, lifetime: number,
  ): Promise<void> {
    const id = randomBytes(32).toString('base64url');
    const [row] = await this.tx.insert(schema.sessions).values({
      idHash: hashSecret(id), userId, tenantId, attributes, remoteAddress: this.remoteAddress,
      expiresAt: new Date(Date.now() + lifetime),
    }).returning();
    this.current = row ?? null;
    this.cookies.push(this.cookie(id));
  }

  private cookie(id: string): string {
    const parts = [`${SESSION_COOKIE}=${id}`, 'Path=/'];
    const timeout = this.config.number(Keys.WEB_SESSION_TIMEOUT);
    if (timeout > 0) parts.push(`Max-Age=${timeout}`);
    const sameSite = this.config.string(Keys.WEB_SAME_SITE_COOKIE)?.toLowerCase();
    if (sameSite === 'none' || this.config.webUrl.startsWith('https://')) parts.push('Secure');
    parts.push('HttpOnly');
    if (sameSite === 'lax' || sameSite === 'strict' || sameSite === 'none') {
      parts.push(`SameSite=${sameSite.charAt(0).toUpperCase()}${sameSite.slice(1)}`);
    }
    return parts.join('; ');
  }
}

/** Removes sessions that ran out. Meant for a daily job. */
export async function deleteExpiredSessions(tx: Transaction): Promise<void> {
  await tx.delete(schema.sessions).where(sql`${schema.sessions.expiresAt} < now()`);
}
