// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript, with tenants.
import { GeneralSecurityException } from '../auth/crypto';
import type { LoginResult } from '../auth/login';
import { OpenIdProvider } from '../auth/openid';
import type { RequestContext } from '../context';
import { ApiException, CodeRequiredException, HttpException, NullPointerException, SecurityException } from '../errors';
import { create, RevokedToken, User } from '../model/index';
import { entity, jsonText, noContent, redirect } from '../reply';
import { FORM_TYPE, type Route } from '../route';
import { serviceAccount } from '../permissions';

/** Starts a session for a user and continues the request as that user. */
export async function startSession(
  context: RequestContext, user: User, limits: Pick<LoginResult, 'expiration' | 'tokenId'>,
): Promise<void> {
  const { expiration, tokenId } = limits;
  await context.system(() => context.sessions.signIn({
    userId: user.id, tenantId: user.tenantId || context.firstTenantId, expiration, tokenId,
  }));
  await context.actAs(user);
  await context.audit.login(user.id);
}

const NO_LIMITS = { expiration: null, tokenId: null };

async function getSession(context: RequestContext): Promise<Response> {
  const { sessions, login, query } = context;
  const token = query.string('token');
  if (token !== null) {
    let result: LoginResult | null;
    try {
      result = await context.system(() => login.byToken(token));
    } catch (error) {
      if (error instanceof SecurityException || error instanceof GeneralSecurityException) {
        throw new HttpException(401);
      }
      throw error;
    }
    if (!result) {
      throw new NullPointerException('org.traccar.model.User.getId()', 'user');
    }
    await startSession(context, result.user, result);
    return entity(User, result.user);
  }

  const { session } = sessions;
  if (session && sessions.isOriginValid()) {
    // Not the user of the request: that one is missing when the account is disabled or used a password header.
    const { userId } = session;
    const user = session.attributes.serviceAccount ? serviceAccount()
      : userId === null ? null : await context.system(() => context.storage.getById(User, userId));
    if (user) return entity(User, user);
  }
  throw new HttpException(404);
}

/** Continues as a managed user, for support by their manager. */
async function switchUser(context: RequestContext): Promise<Response> {
  const { userId, storage, permissions, config, path, principal } = context;
  const id = path.long('id');
  await permissions.checkUser(userId, id);
  const user = await storage.getById(User, id);
  if (!user) {
    throw new NullPointerException('org.traccar.model.User.getId()', 'user');
  }
  if (config.mode === 'saas') await permissions.checkPlatformAdmin(userId, user);
  await startSession(context, user, principal!);
  return entity(User, user);
}

async function signIn(context: RequestContext): Promise<Response> {
  const form = await context.form();
  const [email, password, code] = [form.string('email'), form.string('password'), form.optionalInt('code')];
  let result: LoginResult | null;
  try {
    result = await context.system(() => context.login.byPassword(email, password, code));
  } catch (error) {
    if (error instanceof CodeRequiredException) {
      throw new HttpException(401, { 'WWW-Authenticate': 'TOTP' });
    }
    throw error;
  }
  if (!result) {
    await context.system(() => context.audit.failedLogin());
    context.logger.info('Login failed', { address: context.address });
    throw new HttpException(401);
  }
  await startSession(context, result.user, NO_LIMITS);
  return entity(User, result.user);
}

async function signOut(context: RequestContext): Promise<Response> {
  await context.audit.logout(context.userId);
  await context.system(() => context.sessions.invalidate());
  return noContent();
}

const earliest = (first: Date | null, second: Date | null) =>
  ((first?.getTime() ?? Infinity) <= (second?.getTime() ?? Infinity) ? first : second);

async function requestToken(context: RequestContext): Promise<Response> {
  const form = await context.form();
  const expiration = earliest(form.date('expiration'), context.principal!.expiration);
  const token = await context.tokens.generate(context.userId, expiration, 'access');
  const { id } = await context.tokens.decode(token);
  await context.audit.token(context.userId, id);
  return jsonText(token);
}

async function revokeToken(context: RequestContext): Promise<Response> {
  const form = await context.form();
  const { id } = await context.tokens.decode(form.string('token'));
  await context.storage.addObject(RevokedToken, create(RevokedToken, { id }), { include: ['id'] });
  return noContent();
}

function openId(context: RequestContext): OpenIdProvider {
  const provider = OpenIdProvider.fromConfig(context.config);
  if (!provider) {
    throw new ApiException('java.lang.UnsupportedOperationException', 'OpenID not enabled');
  }
  return provider;
}

async function openIdCallback(context: RequestContext): Promise<Response> {
  const user = await openId(context).handleCallback(context);
  await startSession(context, user, NO_LIMITS);
  return redirect(`${context.config.webUrl}/?openid=success`);
}

const FORM = [FORM_TYPE];

export const sessionRoutes: Route[] = [
  { method: 'GET', path: '/session', public: true, handle: getSession },
  { method: 'POST', path: '/session', public: true, consumes: FORM, handle: signIn },
  { method: 'DELETE', path: '/session', consumes: FORM, handle: signOut },
  { method: 'POST', path: '/session/token', consumes: FORM, handle: requestToken },
  { method: 'POST', path: '/session/token/revoke', consumes: FORM, handle: revokeToken },
  {
    method: 'GET', path: '/session/openid/auth', public: true, produces: null,
    handle: async (context) => redirect(await openId(context).createAuthUri(context)),
  },
  { method: 'GET', path: '/session/openid/callback', public: true, produces: null, handle: openIdCallback },
  { method: 'GET', path: '/session/:id', handle: switchUser },
];
