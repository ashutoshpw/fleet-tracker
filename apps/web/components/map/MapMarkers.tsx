// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useRef } from 'react';
import type { GeoJSONSource, MapLayerMouseEvent } from 'maplibre-gl';
import { useCatchCallback, useDesktop } from '@/lib/hooks';
import { useAttributePreference } from '@/lib/preferences';
import type { Coordinate } from '@/store/session';
import { getMap } from './core/map';
import { findFonts, toMapCoordinates } from './core/map-util';
import { useMapLayer, type MapLayer } from './core/useMapLayer';

export interface MapMarker {
  id?: number;
  deviceId?: number;
  latitude: number;
  longitude: number;
  /** The name of a map image, see map-images.ts. */
  image?: string;
  title?: string;
  /** Degrees. */
  rotation?: number;
  /** Shows an arrow that points to `rotation`. */
  direction?: boolean;
}

interface Props {
  markers: readonly MapMarker[];
  showTitles?: boolean;
  /** Puts markers that are close together into one, with a number. */
  cluster?: boolean;
  /** Draws the arrows of markers with `direction`. */
  direction?: boolean;
  onClick?: (marker: { id: number; deviceId: number }) => void;
  disabled?: boolean;
}

export const showPointer = () => {
  getMap().getCanvas().style.cursor = 'pointer';
};
export const hidePointer = () => {
  getMap().getCanvas().style.cursor = '';
};

export function MapMarkers({ markers, showTitles, cluster, direction, onClick, disabled }: Props) {
  const desktop = useDesktop();
  const iconScale = useAttributePreference('iconScale', desktop ? 0.75 : 1);

  // Listeners stay on the map while the props change, so they read the latest ones from here.
  const latest = useRef({ onClick, disabled });
  useEffect(() => {
    latest.current = { onClick, disabled };
  });

  const onMarkerClick = (event: MapLayerMouseEvent) => {
    const properties = event.features?.[0]?.properties;
    if (!latest.current.disabled && properties) {
      event.preventDefault();
      latest.current.onClick?.(properties as { id: number; deviceId: number });
    }
  };

  const onClusterClick = useCatchCallback(async (event: MapLayerMouseEvent) => {
    const feature = event.features?.[0];
    if (latest.current.disabled || feature?.geometry.type !== 'Point') {
      return;
    }
    event.preventDefault();
    const center = feature.geometry.coordinates as Coordinate;
    const source = getMap().getSource<GeoJSONSource>(feature.source);
    const zoom = await source?.getClusterExpansionZoom(Number(feature.properties.cluster_id));
    getMap().easeTo({ center, zoom });
  }, []);

  const fonts = findFonts(getMap());
  const layers: MapLayer[] = [
    {
      type: 'symbol',
      filter: ['!has', 'point_count'],
      layout: {
        'icon-image': '{image}',
        'icon-size': iconScale,
        'icon-allow-overlap': true,
        'symbol-sort-key': ['get', 'id'],
        ...(showTitles && {
          'text-field': '{title}',
          'text-allow-overlap': true,
          'text-anchor': 'bottom',
          'text-offset': [0, -2 * iconScale],
          'text-font': fonts,
          'text-size': 12,
        }),
      },
      ...(showTitles && { paint: { 'text-halo-color': 'white', 'text-halo-width': 1 } }),
      ...(onClick && {
        on: { mouseenter: showPointer, mouseleave: hidePointer, click: onMarkerClick },
      }),
    },
    ...(direction
      ? [
          {
            key: 'direction',
            type: 'symbol',
            filter: ['all', ['!has', 'point_count'], ['==', 'direction', true]],
            layout: {
              'icon-image': 'direction',
              'icon-size': iconScale,
              'icon-allow-overlap': true,
              'icon-rotate': ['get', 'rotation'],
              'icon-rotation-alignment': 'map',
            },
          } satisfies MapLayer,
        ]
      : []),
    ...(cluster
      ? [
          {
            key: 'clusters',
            type: 'symbol',
            filter: ['has', 'point_count'],
            layout: {
              'icon-image': 'background',
              'icon-size': iconScale,
              'icon-allow-overlap': true,
              'text-field': '{point_count_abbreviated}',
              'text-font': fonts,
              'text-size': 13,
              'text-allow-overlap': true,
            },
            on: { mouseenter: showPointer, mouseleave: hidePointer, click: onClusterClick },
          } satisfies MapLayer,
        ]
      : []),
  ];

  useMapLayer({
    source: cluster ? { cluster: true, clusterMaxZoom: 14, clusterRadius: 50 } : undefined,
    layers,
    layersDeps: [showTitles, cluster, direction, iconScale, Boolean(onClick), onClusterClick],
    data: {
      type: 'FeatureCollection',
      features: markers.map(({ latitude, longitude, image, title, rotation, ...marker }) => ({
        type: 'Feature',
        geometry: { type: 'Point', coordinates: toMapCoordinates(longitude, latitude) },
        properties: {
          id: marker.id,
          deviceId: marker.deviceId,
          image: image || 'default-neutral',
          title: title ?? '',
          rotation: rotation ?? 0,
          direction: marker.direction ?? false,
        },
      })),
    },
    dataDeps: [markers, showTitles],
  });

  return null;
}
