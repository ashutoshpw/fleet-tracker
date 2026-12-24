import type { Database } from '@fleet/db';
import { Hono } from 'hono';
import { CryptoManager } from './auth/crypto';
import { OidcSessionManager } from './auth/oidc';
import { TokenManager } from './auth/tokens';
import { Config, Keys } from './config/index';
import type { Services } from './context';
import { dispatch, errorResponse, httpError } from './dispatch';
import { createLogger, errorText } from './logger';
import { createMailer } from './mail/index';
import { sendNotification } from './notificators/index';
import { handleMcp } from './mcp';
import { empty } from './reply';
import { JSON_TYPE, type Route } from './route';
import { routes } from './routes';
import { ServerClient } from './server-client';
import { UsageCounter } from './usage';

export type AppDependencies = Pick<Services, 'db'>
  & Partial<Pick<Services, 'config' | 'logger' | 'mailer' | 'server' | 'waitUntil' | 'connectionAddress' | 'sendNotification'>>;

function addCorsHeaders(response: Response, request: Request, allowed: string | undefined): void {
  const { headers } = response;
  headers.set('Access-Control-Allow-Headers', 'origin, content-type, accept, authorization');
  headers.set('Access-Control-Allow-Credentials', 'true');
  headers.set('Access-Control-Allow-Methods', 'GET, POST, PUT, DELETE, OPTIONS');
  const origin = request.headers.get('Origin');
  if (origin === null) {
    headers.set('Access-Control-Allow-Origin', '*');
  } else {
    headers.append('Vary', 'Origin');
    if (allowed === '*' || allowed === origin) {
      headers.set('Access-Control-Allow-Origin', origin);
    }
  }
}

/** A regular expression for a Hono path such as /devices/:id/:type{image|icon}. */
function pathPattern(path: string): RegExp {
  const source = path.split('/').map((segment) => {
    const match = /^:\w+(?:\{(.+)\})?(.*)$/.exec(segment);
    if (match) return `(?:${match[1] ?? '[^/]+'})${match[2]!.replace(/\W/g, '\\$&')}`;
    return segment === '*' ? '.*' : segment.replace(/\W/g, '\\$&');
  }).join('/');
  return new RegExp(`^${source}/?$`);
}

export function createServices(dependencies: AppDependencies): Services {
  const { db }: { db: Database } = dependencies;
  const config = dependencies.config ?? new Config();
  const logger = dependencies.logger ?? createLogger(config);
  const crypto = new CryptoManager(db);
  return {
    db,
    config,
    logger,
    mailer: dependencies.mailer ?? createMailer(config, logger),
    server: dependencies.server ?? ServerClient.fromConfig(config),
    tokens: new TokenManager(crypto),
    oidc: new OidcSessionManager(config, crypto),
    sendNotification: dependencies.sendNotification ?? sendNotification,
    waitUntil: dependencies.waitUntil ?? ((promise) => {
      promise.catch((error: unknown) => logger.warn('Background task failed', { error: errorText(error) }));
    }),
    connectionAddress: dependencies.connectionAddress ?? (() => null),
  };
}

/** The API of Fleet, with every path below /api. */
export function createApp(dependencies: AppDependencies): Hono {
  const services = createServices(dependencies);
  const usage = new UsageCounter(services.db, services.logger);
  const allowedOrigin = services.config.string(Keys.WEB_ORIGIN);
  const patterns = routes.map((route: Route) => ({ route, pattern: pathPattern(route.path) }));

  const app = new Hono({ strict: false }).basePath('/api');

  app.use('*', async (c, next) => {
    await next();
    addCorsHeaders(c.res, c.req.raw, allowedOrigin);
    if (usage.due) services.waitUntil(usage.flush());
    services.waitUntil(services.logger.flush());
  });

  for (const route of routes) {
    app.on(route.method, route.path, (c) =>
      dispatch(services, usage, route, c.req.raw, c.req.param() as Record<string, string>));
  }

  if (services.config.boolean(Keys.WEB_MCP_ENABLE)) {
    const get = async (path: string, authorization: string) => app.request(`/api${path}`, {
      headers: { Authorization: authorization, Accept: JSON_TYPE },
    });
    const whoami: Route = { method: 'GET', path: '/mcp', handle: async () => empty() };
    app.all('/mcp', (c) => handleMcp(c.req.raw, {
      get,
      authenticate: async (authorization) =>
        (await dispatch(services, usage, whoami, new Request(c.req.url, { headers: { Authorization: authorization } }), {})).ok,
    }));
  }

  app.all('*', (c) => {
    const path = c.req.path.slice('/api'.length) || '/';
    const methods = new Set(patterns.filter(({ pattern }) => pattern.test(path)).map(({ route }) => route.method));
    if (methods.size === 0) {
      return errorResponse(services, c.req.raw, httpError(404, 'NotFoundException'), null);
    }
    const allow = [...(methods.has('GET') ? ['HEAD'] : []), ...methods, 'OPTIONS'];
    if (c.req.method === 'OPTIONS') {
      return new Response(allow.join(', '), {
        headers: { 'Content-Type': 'text/plain', Allow: allow.join(',') },
      });
    }
    return errorResponse(services, c.req.raw,
      httpError(405, 'NotAllowedException', { Allow: allow.filter((method) => method !== 'HEAD').join(',') }), null);
  });

  return app;
}
