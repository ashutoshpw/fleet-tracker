import { HttpException } from '../errors';
import type { Route } from '../route';

/** Placeholder until the report routes are written. */
export const reportsRoutes: Route[] = [{
  method: 'GET',
  path: '/reports/*',
  produces: null,
  handle: async () => {
    throw new HttpException(501);
  },
}];
