import { randomBytes } from 'node:crypto';
import type { Config } from '../config/index';
import type { RequestContext } from '../context';
import { SecurityException, UnverifiedEmailException } from '../errors';
import { errorText } from '../logger';
import { User } from '../model/index';
import { redirect } from '../reply';
import { startSession } from '../resources/session';
import type { Route } from '../route';
import { readCookie } from '../auth/sessions';
import { equals } from '../storage/index';

const DEFAULT_URL = 'https://auth.w3dev.app';
const STATE_COOKIE = 'fleet_w3dev_state';
const COOKIE_PATH = '/api/fleet/w3dev';
const STATE_SECONDS = 600;

export const w3devClientId = (config: Config): string | undefined => config.env('W3DEV_AUTH_CLIENT_ID');
const authUrl = (config: Config) => (config.env('W3DEV_AUTH_URL') ?? DEFAULT_URL).replace(/\/$/, '');

function stateCookie(config: Config, value: string, maxAge: number): string {
  const secure = config.webUrl.startsWith('https://') ? '; Secure' : '';
  return `${STATE_COOKIE}=${value}; Path=${COOKIE_PATH}; Max-Age=${maxAge}${secure}; HttpOnly; SameSite=Lax`;
}

/** Sends the visitor back to the sign-in page, which explains the reason. */
function failed(config: Config, reason: 'disabled' | 'state' | 'exchange' | 'refused' | 'unverified'): Response {
  const response = redirect(`${config.webUrl}/login?error=w3dev_${reason}`);
  response.headers.append('Set-Cookie', stateCookie(config, '', 0));
  return response;
}

async function startLogin({ config }: RequestContext): Promise<Response> {
  const clientId = w3devClientId(config);
  if (!clientId) return failed(config, 'disabled');
  // The callback only accepts the state that this browser holds, so nobody can sign a visitor in as someone else.
  const state = randomBytes(24).toString('base64url');
  const url = new URL(`${authUrl(config)}/login`);
  url.searchParams.set('client_id', clientId);
  url.searchParams.set('returnUrl', `${config.webUrl}${COOKIE_PATH}/callback?state=${state}`);
  const response = redirect(url.href);
  response.headers.append('Set-Cookie', stateCookie(config, state, STATE_SECONDS));
  return response;
}

interface Identity {
  email: string;
  name: string | null;
}

async function exchangeCode(config: Config, clientId: string, code: string): Promise<Identity | null> {
  const response = await fetch(`${authUrl(config)}/api/auth/exchange`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Origin: new URL(config.webUrl).origin },
    body: JSON.stringify({ auth_code: code, code, client_id: clientId }),
    signal: AbortSignal.timeout(10_000),
  });
  if (!response.ok) return null;
  const { user } = await response.json() as { user?: Record<string, unknown> };
  if (typeof user?.email !== 'string' || !user.email.includes('@')) return null;
  if (user.emailVerified === false || user.email_verified === false) return null;
  return { email: user.email, name: typeof user.name === 'string' && user.name ? user.name : null };
}

async function finishLogin(context: RequestContext): Promise<Response> {
  const { config, query, request, storage, login, logger } = context;
  const clientId = w3devClientId(config);
  if (!clientId) return failed(config, 'disabled');
  const state = readCookie(request.headers.get('Cookie'), STATE_COOKIE);
  const code = query.string('auth_code') ?? query.string('code');
  const returnedClient = query.string('client_id');
  if (!state || state !== query.string('state') || (returnedClient !== null && returnedClient !== clientId)) {
    return failed(config, 'state');
  }

  let identity: Identity | null = null;
  try {
    identity = code ? await exchangeCode(config, clientId, code) : null;
  } catch (error) {
    logger.warn('w3dev sign-in failed', { error: errorText(error) });
  }
  if (!identity) return failed(config, 'exchange');

  const { email, name } = identity;
  let user: User;
  try {
    ({ user } = await context.system(async () => {
      // The name is only a start; people can change it in Fleet afterwards.
      const known = await storage.getObject(User, { condition: equals('email', email.toLowerCase()) });
      return login.byIdentity(email, known ? null : name, null);
    }));
  } catch (error) {
    if (error instanceof UnverifiedEmailException) return failed(config, 'unverified');
    if (error instanceof SecurityException) return failed(config, 'refused');
    throw error;
  }
  await startSession(context, user, { expiration: null, tokenId: null });
  const response = redirect(`${config.webUrl}/`);
  response.headers.append('Set-Cookie', stateCookie(config, '', 0));
  return response;
}

export const w3devRoutes: Route[] = [
  { method: 'GET', path: '/fleet/w3dev/login', public: true, produces: null, handle: startLogin },
  { method: 'GET', path: '/fleet/w3dev/callback', public: true, produces: null, handle: finishLogin },
];
