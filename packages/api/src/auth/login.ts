// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript, with tenants.
import { timingSafeEqual } from 'node:crypto';
import { sql } from 'drizzle-orm';
import { type Config, Keys } from '../config/index';
import { ApiException, CodeRequiredException, NullPointerException, SecurityException, UnverifiedEmailException, WrongCodeException } from '../errors';
import { create, User } from '../model/index';
import { serviceAccount } from '../permissions';
import { equals, type Storage } from '../storage/index';
import { validatePassword } from './hashing';
import type { LdapProvider } from './ldap';
import type { SessionManager } from './sessions';
import type { TokenManager } from './tokens';
import { verifyTotp } from './totp';

export interface LoginResult {
  user: User;
  expiration: Date | null;
  tokenId: bigint | null;
}

export interface UserPlacement {
  /** Creates a user that signs in for the first time, in the tenant where it belongs. */
  addUser(user: User): Promise<User>;
  /** Whether a first-time user may be created although registration is closed. */
  registrationAllowed(): Promise<boolean>;
}

/** Slows down people who guess passwords and codes. */
export interface AttemptLimiter {
  /** Rejects when there were too many failures for this name. */
  check(login: string): Promise<void>;
  failed(login: string): void;
}

export function setUserDefaults(user: User, config: Config): void {
  user.deviceLimit = config.number(Keys.USERS_DEFAULT_DEVICE_LIMIT);
  const days = config.number(Keys.USERS_DEFAULT_EXPIRATION_DAYS);
  if (days > 0) {
    user.expirationTime = new Date(Date.now() + days * 86_400_000);
  }
}

/** Remembers that the email belongs to this user. */
export async function markVerified(storage: Storage, userId: number): Promise<void> {
  await storage.execute(sql`UPDATE tc_users SET emailverified = true WHERE id = ${userId}`);
}

function sameText(first: string, second: string): boolean {
  const a = Buffer.from(first);
  const b = Buffer.from(second);
  return a.length === b.length && timingSafeEqual(a, b);
}

/** Finds out who a request or a password belongs to. Storage must be in system mode: users of all tenants sign in here. */
export class LoginService {
  constructor(
    private readonly storage: Storage,
    private readonly config: Config,
    private readonly tokens: TokenManager,
    private readonly ldap: LdapProvider | null,
    private readonly placement: UserPlacement,
    private readonly attempts: AttemptLimiter,
  ) {}

  async bySession(sessions: SessionManager): Promise<LoginResult | null> {
    const { session } = sessions;
    if (!session || !sessions.isOriginValid()) return null;
    const { expiration, tokenId } = session.attributes;
    if (expiration && new Date(expiration).getTime() < Date.now()) {
      await sessions.invalidate();
      return null;
    }
    if (session.attributes.serviceAccount) {
      return { user: serviceAccount(), expiration: null, tokenId: null };
    }
    if (session.userId === null) return null;
    const user = await this.storage.getById(User, session.userId);
    if (!user) return null;
    await this.checkEnabled(user);
    if (tokenId) {
      await this.tokens.checkRevoked(this.storage, BigInt(tokenId));
    }
    await sessions.extend();
    return {
      user, expiration: expiration ? new Date(expiration) : null, tokenId: tokenId ? BigInt(tokenId) : null,
    };
  }

  async byHeader(header: string): Promise<LoginResult | null> {
    const [scheme = '', credentials] = header.split(' ');
    if (credentials === undefined) {
      throw new ApiException('java.lang.ArrayIndexOutOfBoundsException', 'Index 1 out of bounds for length 1');
    }
    switch (scheme.toLowerCase()) {
      case 'bearer':
        return this.byToken(credentials);
      case 'basic': {
        const decoded = Buffer.from(credentials, 'base64').toString('utf8');
        const separator = decoded.indexOf(':');
        if (separator < 0) {
          throw new ApiException('java.lang.ArrayIndexOutOfBoundsException', 'Index 1 out of bounds for length 1');
        }
        return this.byPassword(decoded.slice(0, separator), decoded.slice(separator + 1), null);
      }
      default:
        throw new SecurityException('Unsupported authorization scheme');
    }
  }

  async byToken(token: string): Promise<LoginResult | null> {
    const serviceToken = this.config.string(Keys.WEB_SERVICE_ACCOUNT_TOKEN);
    if (serviceToken && sameText(serviceToken, token)) {
      return { user: serviceAccount(), expiration: null, tokenId: null };
    }
    const data = await this.tokens.verify(this.storage, token, 'access');
    const user = await this.storage.getById(User, data.userId);
    if (!user) return null;
    await this.checkEnabled(user);
    return { user, expiration: data.expiration, tokenId: data.id };
  }

  async byPassword(email: string | null, password: string | null, code: number | null): Promise<LoginResult | null> {
    if (this.config.boolean(Keys.OPENID_FORCE)) return null;
    if (email === null) {
      throw new NullPointerException('String.trim()', 'email');
    }
    const login = email.trim().toLowerCase();
    await this.attempts.check(login);
    let result: LoginResult | null;
    try {
      result = await this.matchPassword(login, password, code);
    } catch (error) {
      if (error instanceof WrongCodeException) this.attempts.failed(login);
      throw error;
    }
    if (!result) this.attempts.failed(login);
    return result;
  }

  private async matchPassword(login: string, password: string | null, code: number | null): Promise<LoginResult | null> {
    const byEmail = await this.storage.getObject(User, { condition: equals('email', login) });
    // Login names are not unique, and tenants choose them independently.
    const candidates = byEmail ? [byEmail]
      : await this.storage.getObjects(User, { condition: equals('login', login), order: { column: 'id' } });
    for (const user of candidates) {
      if (await this.isPasswordValid(user, password)) {
        this.checkCode(user, code);
        await this.checkEnabled(user);
        return { user, expiration: null, tokenId: null };
      }
    }
    if (candidates.length > 0) return null;
    if (this.ldap && await this.ldap.login(login, password)) {
      const user = await this.placement.addUser(await this.ldap.getUser(login));
      await this.checkEnabled(user);
      return { user, expiration: null, tokenId: null };
    }
    return null;
  }

  private async isPasswordValid(user: User, password: string | null): Promise<boolean> {
    if (this.ldap && user.login !== null && await this.ldap.login(user.login, password)) return true;
    // Someone who only ever signed in through another service. Traccar fails here with an internal error.
    if (user.hashedPassword === null) return false;
    return !this.config.boolean(Keys.LDAP_FORCE) && validatePassword(password, user.hashedPassword, user.salt);
  }

  /** Signs in someone that an identity provider vouches for, and creates the user the first time. */
  async byIdentity(email: string, name: string | null, administrator: boolean | null): Promise<LoginResult> {
    let user = await this.storage.getObject(User, { condition: equals('email', email.toLowerCase()) });
    if (!user) {
      if (!(await this.placement.registrationAllowed())) {
        throw new SecurityException('Registration disabled');
      }
      user = create(User, { name: name ?? email, email: email.trim().toLowerCase(), fixedEmail: true });
      setUserDefaults(user, this.config);
      if (administrator !== null) user.administrator = administrator;
      user = await this.placement.addUser(user);
      await markVerified(this.storage, user.id);
    } else {
      // Registration doesn't check the email, so in saas mode the account may be a trap that a stranger has set up.
      if (this.config.mode === 'saas' && !user.emailVerified && user.hashedPassword !== null) {
        throw new UnverifiedEmailException();
      }
      if (!user.emailVerified) await markVerified(this.storage, user.id);
      const roleChanged = administrator !== null && user.fixedEmail && user.administrator !== administrator;
      const nameChanged = name !== null && name !== user.name;
      if (roleChanged || nameChanged) {
        if (nameChanged) user.name = name;
        if (roleChanged) user.administrator = administrator;
        await this.storage.updateObject(User, user, {
          columns: { include: ['name', 'administrator'] }, condition: equals('id', user.id),
        });
      }
    }
    await this.checkEnabled(user);
    return { user, expiration: null, tokenId: null };
  }

  async checkEnabled(user: User): Promise<void> {
    if (user.disabled) {
      throw new SecurityException('User is disabled');
    }
    if (user.expirationTime && Date.now() > user.expirationTime.getTime()) {
      throw new SecurityException('User has expired');
    }
    const [tenant] = await this.storage.execute<{ disabled: boolean }>(
      sql`SELECT disabled FROM fleet_tenants WHERE id = ${user.tenantId}`);
    if (tenant?.disabled) {
      throw new SecurityException('Tenant is disabled');
    }
  }

  private checkCode(user: User, code: number | null): void {
    if (!user.totpKey) return;
    if (code === null) throw new CodeRequiredException();
    if (!verifyTotp(user.totpKey, code)) {
      throw new WrongCodeException();
    }
  }
}
