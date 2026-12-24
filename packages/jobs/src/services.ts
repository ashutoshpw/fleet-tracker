import { Config } from '@fleet/api/config';
import { createLogger, CryptoManager, type Logger, ServerClient, TokenManager } from '@fleet/api/jobs';
import { createMailer, type Mailer } from '@fleet/api/mail';
import { Server } from '@fleet/api/models';
import { Storage } from '@fleet/api/storage';
import { createDb, type Database, withSystem, withTenant } from '@fleet/db';

/** What the jobs work with. */
export interface Services {
  db: Database;
  config: Config;
  logger: Logger;
  mailer: Mailer;
  server: ServerClient;
  tokens: TokenManager;
}

export function createServices({ db, ...given }: Pick<Services, 'db'> & Partial<Services>): Services {
  const config = given.config ?? new Config();
  const logger = given.logger ?? createLogger(config, 'fleet-jobs');
  return {
    db,
    config,
    logger,
    mailer: given.mailer ?? createMailer(config, logger),
    server: given.server ?? ServerClient.fromConfig(config),
    tokens: given.tokens ?? new TokenManager(new CryptoManager(db)),
  };
}

let shared: Services | undefined;

/** The services of this process, by its environment. Created at first use, so that a build needs no database. */
export function sharedServices(): Services {
  if (!shared) {
    const url = process.env.DATABASE_URL;
    if (!url) throw new Error('DATABASE_URL is not set');
    shared = createServices({ db: createDb(url) });
  }
  return shared;
}

/** Runs work in a transaction that sees only one tenant. */
export const inTenant = <T>({ db }: Services, tenantId: number, work: (storage: Storage) => Promise<T>): Promise<T> =>
  withTenant(db, tenantId, (tx) => work(new Storage(tx)));

/** Runs work in a transaction that sees every tenant. */
export const inSystem = <T>({ db }: Services, work: (storage: Storage) => Promise<T>): Promise<T> =>
  withSystem(db, (tx) => work(new Storage(tx)));

export async function tenantServer(storage: Storage): Promise<Server> {
  const server = await storage.getObject(Server, { order: { column: 'id' } });
  if (!server) throw new Error('The tenant has no server row');
  return server;
}
