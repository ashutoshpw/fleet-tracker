import type { InngestFunction } from 'inngest';
import { serve as serveFetch } from 'inngest/edge';
import { inngest } from './client';
import { deleteExpired, deleteTemporaryUsers, maintainHistory } from './functions/clean-up';
import { findExpired, sendExpiration } from './functions/expirations';
import { checkInactivity, findInactivity } from './functions/inactivity';
import { deliverNotification } from './functions/notification';
import { findReports, mailReport, sendScheduledReport } from './functions/reports';
import { collectStatistics } from './functions/statistics';
import { type Services, sharedServices } from './services';

export { inngest } from './client';
export { createServices, type Services } from './services';

/** The jobs of Fleet on services of one's own, as the tests need them. */
export const createFunctions = (services: () => Services): InngestFunction.Any[] => [
  deliverNotification, mailReport, findReports, sendScheduledReport, findInactivity, checkInactivity, findExpired,
  sendExpiration, deleteTemporaryUsers, deleteExpired, maintainHistory, collectStatistics,
].map((create) => create(services));

/** The jobs of Fleet, set up by the environment. */
export const functions = createFunctions(sharedServices);

/** Answers Inngest at any URL, for hosts that speak Request and Response. */
export const handler: (request: Request) => Promise<Response> = serveFetch({ client: inngest, functions });
