import { fleetRoutes } from './fleet/routes';
import { reportsRoutes } from './reports/index';
import { accountRoutes } from './resources/account';
import { commandRoutes } from './resources/commands';
import { deviceRoutes } from './resources/devices';
import { mediaRoutes } from './resources/media';
import { notificationRoutes } from './resources/notifications';
import { oidcRoutes } from './resources/oidc';
import { permissionRoutes } from './resources/permissions';
import { positionRoutes } from './resources/positions';
import { serverRoutes } from './resources/server';
import { sessionRoutes } from './resources/session';
import { simpleRoutes } from './resources/simple';
import { userRoutes } from './resources/users';
import type { Route } from './route';

/** Every route. The first match wins, so fixed paths stand before those with parameters. */
export const routes: Route[] = [
  ...sessionRoutes,
  ...serverRoutes,
  ...accountRoutes,
  ...userRoutes,
  ...deviceRoutes,
  ...positionRoutes,
  ...commandRoutes,
  ...notificationRoutes,
  ...simpleRoutes,
  ...permissionRoutes,
  ...reportsRoutes,
  ...oidcRoutes,
  ...mediaRoutes,
  ...fleetRoutes,
];
