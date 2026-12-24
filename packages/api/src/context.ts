import { type Database, enterSystem, enterTenant, type Transaction } from '@fleet/db';
import { AuditLog, remoteAddress, vouchedAddress } from './audit';
import { LdapProvider } from './auth/ldap';
import { LoginService } from './auth/login';
import { SessionManager } from './auth/sessions';
import type { OidcSessionManager } from './auth/oidc';
import type { TokenManager } from './auth/tokens';
import { type Config, Keys } from './config/index';
import { HttpException, NullPointerException } from './errors';
import { readEntity } from './json/reader';
import { checkLimit, type Limit } from './fleet/rate-limit';
import { errorText, type Logger } from './logger';
import type { Mailer } from './mail/index';
import type { Entity, Fields, Model } from './model/define';
import type { User } from './model/index';
import type { NotificationSender } from './notifications';
import { FormTypeException, Params } from './params';
import { PermissionsService } from './permissions';
import { FORM_TYPE } from './route';
import type { ServerClient } from './server-client';
import { Storage } from './storage/index';
import { hasNoUsers, placeNewUser, signupOpen } from './tenants';

/** What the API needs from its host. createApp() fills in everything but the database. */
export interface Services {
  db: Database;
  config: Config;
  logger: Logger;
  mailer: Mailer;
  server: ServerClient;
  tokens: TokenManager;
  oidc: OidcSessionManager;
  /** Delivers one message to one user, for the test and announcement endpoints. */
  sendNotification: NotificationSender;
  /** Keeps a promise running after the response is sent. */
  waitUntil(promise: Promise<unknown>): void;
  /** Address of the connection, used when no proxy header names the caller. */
  connectionAddress(request: Request): string | null;
}

/** Who is signed in, and the limits of the token or session that they use. */
export interface Principal {
  userId: number;
  expiration: Date | null;
  tokenId: bigint | null;
}

/**
 * Everything a route handler works with. All database access goes through one transaction that is
 * limited to the tenant of the user; it is committed when the handler returns.
 */
export class RequestContext {
  readonly storage: Storage;
  readonly permissions: PermissionsService;
  readonly audit: AuditLog;
  readonly sessions: SessionManager;
  readonly login: LoginService;
  readonly url: URL;
  readonly path: Params;
  readonly query: Params;
  readonly address: string | null;
  readonly config: Config;
  readonly logger: Logger;
  readonly mailer: Mailer;
  readonly server: ServerClient;
  readonly tokens: TokenManager;

  principal: Principal | null = null;
  tenantId: number;
  readonly afterCommit: (() => Promise<unknown>)[] = [];
  /** Failed sign-ins of this request. Counted afterwards, because an error takes back what its transaction wrote. */
  readonly failures: Limit[] = [];

  constructor(
    readonly services: Services,
    /** The transaction of this request, for queries that Storage does not cover. */
    readonly tx: Transaction,
    readonly request: Request,
    pathParameters: Record<string, string>,
    /** Tenant of visitors who are not signed in. */
    readonly firstTenantId: number,
  ) {
    this.config = services.config;
    this.logger = services.logger;
    this.mailer = services.mailer;
    this.server = services.server;
    this.tokens = services.tokens;
    this.tenantId = firstTenantId;
    this.url = new URL(request.url);
    this.path = new Params('PathParam', new URLSearchParams(pathParameters));
    this.query = new Params('QueryParam', this.url.searchParams);
    this.address = vouchedAddress(request.headers, this.config.env('FLEET_INTERNAL_SECRET')) ?? remoteAddress(request.headers, services.connectionAddress(request), this.config.env('VERCEL') !== undefined);
    this.storage = new Storage(tx);
    this.permissions = new PermissionsService(this.storage);
    this.audit = new AuditLog(this.storage, this.address);
    this.sessions = new SessionManager(tx, this.config, request.headers, this.address);
    const ldapUrl = this.config.string(Keys.LDAP_URL);
    this.login = new LoginService(
      this.storage, this.config, this.tokens, ldapUrl ? new LdapProvider(ldapUrl, this.config, this.logger) : null, {
        addUser: (user) => placeNewUser(this.storage, this.config, user, firstTenantId),
        registrationAllowed: () => this.registrationAllowed(),
      }, {
        check: (login) => checkLimit(tx, this.failedLogins(login)),
        failed: (login) => void this.failures.push(this.failedLogins(login)),
      });
  }

  /** Counted by name and address together, so that nobody can lock out someone else. */
  private failedLogins(login: string): Limit {
    return { scope: 'login', subject: `${login} ${this.address ?? 'unknown'}`, max: 20, windowSeconds: 300 };
  }

  /** Id of the signed-in user, or zero. */
  get userId(): number {
    return this.principal?.userId ?? 0;
  }

  /** Looks across tenants for as long as fn runs. Only for signing in and for platform administration. */
  async system<T>(fn: () => Promise<T>): Promise<T> {
    await enterSystem(this.tx, this.tenantId);
    let result: T;
    try {
      result = await fn();
    } catch (error) {
      // The error may be handled and the request go on. After a failed query this has no effect.
      await enterTenant(this.services.db, this.tx, this.tenantId).catch(() => {});
      throw error;
    }
    await enterTenant(this.services.db, this.tx, this.tenantId);
    return result;
  }

  /** Continues the request in another tenant, or as another user. */
  async actAs(user: User | null, tenantId = user?.tenantId || this.firstTenantId): Promise<void> {
    this.tenantId = tenantId;
    this.permissions.reset(user ?? undefined);
    await enterTenant(this.services.db, this.tx, tenantId);
  }

  /** Whether someone without an account may get one. The first user always may. */
  private async registrationAllowed(): Promise<boolean> {
    if (this.config.boolean(Keys.OPENID_ALLOW_REGISTRATION) || signupOpen(this.config)) return true;
    return await hasNoUsers(this.storage) || (await this.permissions.getServer()).registration;
  }

  /** The request body as a model object, or null when it is empty. */
  async optionalBody<F extends Fields>(model: Model<F>): Promise<Entity<F> | null> {
    return readEntity(model, await this.request.text());
  }

  async body<F extends Fields>(model: Model<F>): Promise<Entity<F>> {
    const entity = await this.optionalBody(model);
    if (!entity) {
      throw new NullPointerException('Object.getClass()', 'entity');
    }
    return entity;
  }

  async form(): Promise<Params> {
    const type = this.request.headers.get('Content-Type')?.split(';')[0]?.trim().toLowerCase();
    if (type !== FORM_TYPE) {
      throw new FormTypeException();
    }
    return new Params('FormParam', new URLSearchParams(await this.request.text()));
  }

  /** Runs after the transaction is committed, without holding up the response. */
  defer(task: () => Promise<unknown>): void {
    this.afterCommit.push(() => task().catch((error: unknown) => {
      this.logger.warn('Follow-up task failed', { path: this.url.pathname, error: errorText(error) });
    }));
  }

  notFound(): HttpException {
    return new HttpException(404);
  }
}
