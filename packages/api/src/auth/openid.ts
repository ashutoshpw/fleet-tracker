// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2023 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2023 Daniel Raper (me@danr.uk), Apache License 2.0. Modified: rewritten in TypeScript.
import { type Config, Keys } from '../config/index';
import type { RequestContext } from '../context';
import type { User } from '../model/index';
import { GeneralSecurityException } from './crypto';
import { randomBytes } from 'node:crypto';

const MOBILE_SCHEME = 'org.traccar.manager:';

interface Endpoints {
  auth: string;
  token: string;
  userInfo: string;
}

const discovered = new Map<string, Promise<Endpoints>>();

async function fetchJson(url: string, init: RequestInit = {}): Promise<Record<string, unknown> | null> {
  const response = await fetch(url, { ...init, signal: AbortSignal.timeout(10_000) });
  return response.ok ? await response.json() as Record<string, unknown> : null;
}

async function discover(issuer: string): Promise<Endpoints> {
  const metadata = await fetchJson(`${issuer.replace(/\/$/, '')}/.well-known/openid-configuration`);
  const { authorization_endpoint: auth, token_endpoint: token, userinfo_endpoint: userInfo } = metadata ?? {};
  if (typeof auth !== 'string' || typeof token !== 'string' || typeof userInfo !== 'string') {
    throw new GeneralSecurityException('OpenID provider metadata is not available');
  }
  return { auth, token, userInfo };
}

/** Signs users in through an OpenID Connect provider that is set in the configuration. */
export class OpenIdProvider {
  private readonly callbackUrl: string;

  private constructor(private readonly config: Config, private readonly clientId: string) {
    this.callbackUrl = `${config.webUrl}/api/session/openid/callback`;
  }

  static fromConfig(config: Config): OpenIdProvider | null {
    const clientId = config.string(Keys.OPENID_CLIENT_ID);
    return clientId ? new OpenIdProvider(config, clientId) : null;
  }

  private endpoints(): Promise<Endpoints> {
    const { config } = this;
    const issuer = config.string(Keys.OPENID_ISSUER_URL);
    if (!issuer) {
      return Promise.resolve({
        auth: config.string(Keys.OPENID_AUTH_URL) ?? '',
        token: config.string(Keys.OPENID_TOKEN_URL) ?? '',
        userInfo: config.string(Keys.OPENID_USERINFO_URL) ?? '',
      });
    }
    let endpoints = discovered.get(issuer);
    if (!endpoints) {
      endpoints = discover(issuer);
      endpoints.catch(() => discovered.delete(issuer));
      discovered.set(issuer, endpoints);
    }
    return endpoints;
  }

  /** Address of the provider's sign-in page. Its state is kept in the session of the visitor. */
  async createAuthUri(context: RequestContext): Promise<string> {
    const url = new URL((await this.endpoints()).auth);
    const state = randomBytes(32).toString('base64url');
    await context.system(() => context.sessions.setOpenIdState(state));
    const scope = ['openid', 'profile', 'email'];
    if (this.config.string(Keys.OPENID_ADMIN_GROUP)) scope.push(this.config.string(Keys.OPENID_GROUPS_CLAIM_NAME));
    for (const [name, value] of Object.entries({
      response_type: 'code', client_id: this.clientId, redirect_uri: this.callbackUrl, scope: scope.join(' '), state,
    })) {
      url.searchParams.set(name, value);
    }
    return url.href;
  }

  private async fetchUserInfo(code: string, redirectUri: string): Promise<Record<string, unknown>> {
    const { token, userInfo } = await this.endpoints();
    const secret = this.config.string(Keys.OPENID_CLIENT_SECRET) ?? '';
    const credentials = `${encodeURIComponent(this.clientId)}:${encodeURIComponent(secret)}`;
    const tokens = await fetchJson(token, {
      method: 'POST',
      headers: {
        Authorization: `Basic ${Buffer.from(credentials).toString('base64')}`,
        'Content-Type': 'application/x-www-form-urlencoded',
        Accept: 'application/json',
      },
      body: new URLSearchParams({ grant_type: 'authorization_code', code, redirect_uri: redirectUri }).toString(),
    });
    if (typeof tokens?.access_token !== 'string') {
      throw new GeneralSecurityException('Unable to authenticate with the OpenID Connect provider');
    }
    const info = await fetchJson(userInfo, { headers: { Authorization: `Bearer ${tokens.access_token}` } });
    if (!info) {
      throw new GeneralSecurityException('Failed to access OpenID Connect user info endpoint');
    }
    return info;
  }

  /** Finishes a sign-in and returns the user, who may be new. */
  async handleCallback(context: RequestContext): Promise<User> {
    const { query } = context;
    const override = query.string('redirect_uri');
    if (override !== null && !override.startsWith(MOBILE_SCHEME)) {
      throw new GeneralSecurityException('Invalid redirect URI');
    }
    const expected = await context.system(() => context.sessions.takeOpenIdState());
    const state = query.string('state');
    if (state === null || state !== expected) {
      throw new GeneralSecurityException('Invalid OpenID state');
    }
    if (query.has('error')) {
      throw new GeneralSecurityException(query.string('error_description') ?? query.string('error') ?? 'Sign-in failed');
    }
    const code = query.string('code');
    if (!code) {
      throw new GeneralSecurityException('Malformed OpenID callback');
    }

    const info = await this.fetchUserInfo(code, override ?? this.callbackUrl);
    if (info.email_verified === false || info.email_verified === 'false') {
      throw new GeneralSecurityException('OpenID email is not verified');
    }
    if (typeof info.email !== 'string') {
      throw new GeneralSecurityException('OpenID provider did not send an email');
    }

    const claim = info[this.config.string(Keys.OPENID_GROUPS_CLAIM_NAME)];
    const groups = Array.isArray(claim) ? claim.map(String) : null;
    const adminGroup = this.config.string(Keys.OPENID_ADMIN_GROUP);
    const allowGroup = this.config.string(Keys.OPENID_ALLOW_GROUP);
    const administrator = adminGroup && groups ? groups.includes(adminGroup) : null;
    if (administrator !== true && allowGroup && !groups?.includes(allowGroup)) {
      throw new GeneralSecurityException('Your OpenID Groups do not permit access');
    }
    const { email, name } = info;
    return context.system(async () =>
      (await context.login.byIdentity(email, typeof name === 'string' ? name : null, administrator)).user);
  }
}
