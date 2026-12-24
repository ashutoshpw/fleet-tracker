// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useMemo } from 'react';
import type { Translate } from '../i18n/types';
import type { AttributeDefinitions } from './types';

export const useGeofenceAttributes = (t: Translate): AttributeDefinitions =>
  useMemo(
    () => ({
      color: {
        name: t('attributeColor'),
        type: 'string',
      },
      mapLineWidth: {
        name: t('attributeMapLineWidth'),
        type: 'number',
      },
      mapLineOpacity: {
        name: t('attributeMapLineOpacity'),
        type: 'number',
      },
      speedLimit: {
        name: t('attributeSpeedLimit'),
        type: 'number',
        dataType: 'speed',
      },
      polylineDistance: {
        name: t('attributePolylineDistance'),
        type: 'number',
        dataType: 'distance',
      },
      hide: {
        name: t('sharedFilterMap'),
        type: 'boolean',
      },
      floor: {
        name: t('attributeGeofenceFloor'),
        type: 'number',
      },
      ceiling: {
        name: t('attributeGeofenceCeiling'),
        type: 'number',
      },
    }),
    [t],
  );
