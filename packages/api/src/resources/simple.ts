// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { pointsKml } from '../export/kml';
import {
  Calendar, Driver, Geofence, Group, Maintenance, Order, Point, User,
} from '../model/index';
import { file } from '../reply';
import type { Route } from '../route';
import { ownedBy } from '../storage/index';
import { objectRoutes } from './objects';

const KML_TYPE = 'application/vnd.google-earth.kml+xml';

/** Kinds of objects that need nothing beyond the common routes. */
export const simpleRoutes: Route[] = [
  ...objectRoutes('/groups', Group, { sortField: 'name', searchColumns: ['name'] }),
  ...objectRoutes('/calendars', Calendar, { sortField: 'name', searchColumns: ['name'] }),
  ...objectRoutes('/orders', Order, { sortField: 'description', searchColumns: ['description'] }),
  {
    method: 'GET',
    path: '/points/kml',
    produces: KML_TYPE,
    async handle({ storage, userId }) {
      const points = await storage.getObjects(Point, { condition: ownedBy(User, userId, Point) });
      return file(pointsKml(points), KML_TYPE);
    },
  },
  ...objectRoutes('/points', Point, { sortField: 'name', searchColumns: ['name'] }),
  ...objectRoutes('/geofences', Geofence, { extended: true, sortField: 'name', searchColumns: ['name'] }),
  ...objectRoutes('/drivers', Driver, { extended: true, sortField: 'name', searchColumns: ['name', 'uniqueId'] }),
  ...objectRoutes('/maintenance', Maintenance, { extended: true, sortField: 'name', searchColumns: ['name'] }),
];
