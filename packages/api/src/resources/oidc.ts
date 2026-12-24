// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2025 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { timingSafeEqual } from 'node:crypto';
import { type AuthorizationCode } from '../auth/oidc';
import { type Config, Keys } from '../config/index';
import type { RequestContext } from '../context';
import { ApiException, HttpException } from '../errors';
import { getString } from '../json/attributes';
import { User } from '../model/index';
import { json, redirect } from '../reply';
import { FORM_TYPE, type Route } from '../route';

interface OidcClient {
  secret: string;
  redirectUris: string[];
}

/** Applications that may sign users in, from `openid.clients` of the user or the configuration: id:secret:uri|uri,... */
function getClients(user: User | null, config: Config): Map<string, OidcClient> {
  const value = (user && getString(user.attributes, Keys.OPENID_CLIENTS.key)) ?? config.string(Keys.OPENID_CLIENTS);
  const clients = new Map<string, OidcClient>();
  for (const entry of value?.trim() ? value.split(',') : []) {
    const [id = '', secret = '', ...rest] = entry.split(':');
    clients.set(id, { secret, redirectUris: rest.join(':').split('|') });
  }
  return clients;
}

function sameSecret(expected: string, given: string | null): boolean {
  const [a, b] = [Buffer.from(expected), Buffer.from(given ?? '')];
  return a.length === b.length && timingSafeEqual(a, b);
}

async function authorize(context: RequestContext): Promise<Response> {
  const { userId, permissions, config, query, services } = context;
  const clientId = query.string('client_id') ?? '';
  const client = getClients(await permissions.getUser(userId), config).get(clientId);
  if (!client) {
    throw new HttpException(401);
  }
  const redirectUri = query.string('redirect_uri') ?? '';
  if (!client.redirectUris.includes(redirectUri)) {
    throw new HttpException(400);
  }
  const code = await context.system(() => services.oidc.issueCode(context.tx, context.tenantId, {
    userId,
    clientId,
    redirectUri,
    scope: query.string('scope')?.trim() || 'openid',
    nonce: query.string('nonce'),
    codeChallenge: query.string('code_challenge'),
    codeChallengeMethod: query.string('code_challenge_method'),
  }));
  const state = query.string('state');
  const parameters = new URLSearchParams({ code, ...(state === null ? {} : { state }) });
  return redirect(`${redirectUri}${redirectUri.includes('?') ? '&' : '?'}${parameters}`);
}

function readCredentials(header: string | null): [string, string] | null {
  if (!header?.startsWith('Basic ')) return null;
  const [id = '', secret = ''] = Buffer.from(header.slice('Basic '.length), 'base64').toString('utf8').split(':');
  return [id, secret];
}

async function exchangeCode(context: RequestContext): Promise<Response> {
  const { storage, tokens, config, request, services } = context;
  const form = await context.form();
  const [clientId, clientSecret] = readCredentials(request.headers.get('Authorization'))
    ?? [form.string('client_id'), form.string('client_secret')];

  const code = form.string('code');
  if (code === null) {
    throw new ApiException('java.lang.NullPointerException',
      'Cannot invoke "Object.hashCode()" because "<parameter1>" is null');
  }
  const found = await context.system(async (): Promise<{ data: AuthorizationCode; user: User | null } | null> => {
    const data = await services.oidc.consumeCode(
      context.tx, code, clientId, form.string('redirect_uri'), form.string('code_verifier'));
    return data && { data, user: await storage.getById(User, data.userId) };
  });
  if (!found) {
    throw new HttpException(400);
  }
  const { data, user } = found;
  const client = getClients(user, config).get(clientId ?? '');
  if (!user || !client || !sameSecret(client.secret, clientSecret) || !client.redirectUris.includes(data.redirectUri)) {
    throw new HttpException(401);
  }

  const token = await tokens.generate(user.id, null, 'access');
  const { expiration } = await tokens.decode(token);
  return json({
    access_token: token,
    token_type: 'Bearer',
    expires_in: Math.max(0, Math.floor((expiration.getTime() - Date.now()) / 1000)),
    id_token: await services.oidc.createIdToken(data, expiration, user),
    scope: data.scope,
  });
}

async function userInfo({ permissions, userId }: RequestContext): Promise<Response> {
  const user = (await permissions.getUser(userId))!;
  return json({ sub: String(user.id), name: user.name, email: user.email });
}

export const oidcRoutes: Route[] = [
  { method: 'GET', path: '/oidc/authorize', produces: null, handle: authorize },
  { method: 'POST', path: '/oidc/token', public: true, consumes: [FORM_TYPE], handle: exchangeCode },
  { method: 'GET', path: '/oidc/userinfo', handle: userInfo },
  {
    method: 'GET', path: '/oidc/jwks', public: true,
    handle: async ({ services }) => json(await services.oidc.jwks()),
  },
];
