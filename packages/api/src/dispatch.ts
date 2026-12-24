import { enterSystem, enterTenant, withSystem, type Database } from '@fleet/db';
import { GeneralSecurityException } from './auth/crypto';
import type { LoginResult } from './auth/login';
import { Keys } from './config/index';
import { RequestContext, type Services } from './context';
import { ApiException, BodyException, HttpException, SecurityException } from './errors';
import { enforceLimit, type Limit } from './fleet/rate-limit';
import { errorText } from './logger';
import { JSON_TYPE, TEXT_TYPE, accepts, consumes, type Route } from './route';
import { firstTenantId } from './tenants';
import type { UsageCounter } from './usage';

/** Answers an error the way Traccar's ResourceErrorHandler does. */
export function errorResponse(services: Services, request: Request, error: unknown, type: string | null = JSON_TYPE): Response {
  if (error instanceof BodyException) {
    return new Response(error.message, { status: 400, headers: { 'Content-Type': TEXT_TYPE } });
  }
  if (!(error instanceof ApiException)) {
    services.logger.error('Request failed', {
      method: request.method, path: new URL(request.url).pathname, error: errorText(error),
    });
    return new Response('java.lang.RuntimeException: Internal error', {
      status: 500, headers: { 'Content-Type': TEXT_TYPE },
    });
  }
  // Traccar prints the whole stack trace by default. Fleet stops after its first line, the part
  // that clients show; the frames would only describe the server.
  const text = services.config.boolean(Keys.WEB_SHOW_STACK_TRACES)
    ? error.javaClass + (error.message && `: ${error.message}`) : error.message;
  return new Response(text, {
    status: error.status,
    headers: { ...(type ? { 'Content-Type': type } : {}), ...(error instanceof HttpException ? error.headers : {}) },
  });
}

export function httpError(status: number, name: string, headers: Record<string, string> = {}): HttpException {
  return new HttpException(status, headers, `jakarta.ws.rs.${name}`);
}

const firstTenants = new WeakMap<Database, Promise<number>>();

function cachedFirstTenant(db: Database): Promise<number> {
  let id = firstTenants.get(db);
  if (!id) {
    id = withSystem(db, firstTenantId);
    id.catch(() => firstTenants.delete(db));
    firstTenants.set(db, id);
  }
  return id;
}

/** Finds the user of a request. A refused sign-in is only logged: public routes still work without one. */
async function authenticate(context: RequestContext): Promise<LoginResult | null> {
  const header = context.request.headers.get('Authorization');
  try {
    await context.sessions.load();
    return header === null ? await context.login.bySession(context.sessions) : await context.login.byHeader(header);
  } catch (error) {
    if (error instanceof SecurityException) {
      context.logger.warn('Authentication error', { reason: error.message, address: context.address });
      return null;
    }
    if (error instanceof GeneralSecurityException) {
      throw new HttpException(500);
    }
    throw error;
  }
}

function unauthorized(request: Request): HttpException {
  const html = request.headers.get('Accept')?.includes('text/html');
  return new HttpException(401, html ? { 'WWW-Authenticate': 'Basic realm="api"' } : {});
}

/** Runs a route in one transaction, limited to the tenant of its user. */
export async function dispatch(
  services: Services, usage: UsageCounter, route: Route, request: Request, parameters: Record<string, string>,
): Promise<Response> {
  const { headers } = request;
  if (route.method !== 'GET' && !consumes(headers.get('Content-Type'), route.consumes ?? [JSON_TYPE])) {
    return errorResponse(services, request, httpError(415, 'NotSupportedException'), null);
  }
  if (route.produces !== null && !accepts(headers.get('Accept'), route.produces ?? JSON_TYPE)) {
    return errorResponse(services, request, httpError(406, 'NotAcceptableException'), null);
  }

  const errorType = route.errorType ?? route.produces ?? JSON_TYPE;
  const tasks: (() => Promise<unknown>)[] = [];
  let failures: readonly Limit[] = [];
  try {
    // Both may open a transaction of their own, which must not wait for the one below.
    await services.tokens.ready();
    const anonymousTenant = await cachedFirstTenant(services.db);

    const response = await services.db.transaction(async (tx) => {
      const context = new RequestContext(services, tx, request, parameters, anonymousTenant);
      failures = context.failures;
      try {
        await enterSystem(tx, anonymousTenant);
        const login = await authenticate(context);
        if (login) {
          const { user, expiration, tokenId } = login;
          context.principal = { userId: user.id, expiration, tokenId };
          context.tenantId = user.tenantId || anonymousTenant;
          usage.register(context.tenantId, user.id);
        } else if (!route.public) {
          throw unauthorized(request);
        }
        await enterTenant(services.db, tx, context.tenantId);
        const result = await route.handle(context);
        for (const cookie of context.sessions.cookies) {
          result.headers.append('Set-Cookie', cookie);
          // Keeps shared caches from storing an answer that carries a session.
          result.headers.set('Expires', 'Thu, 01 Jan 1970 00:00:00 GMT');
        }
        tasks.push(...context.afterCommit);
        return result;
      } catch (error) {
        if (error instanceof HttpException) {
          return errorResponse(services, request, error, errorType);
        }
        throw error;
      }
    });
    for (const task of tasks) services.waitUntil(task());
    return response;
  } catch (error) {
    return errorResponse(services, request, error, errorType);
  } finally {
    for (const limit of failures) {
      // Requests at the same time may use up the limit together. The next one hears of it.
      await withSystem(services.db, (tx) => enforceLimit({ tx }, limit)).catch(() => {});
    }
  }
}
