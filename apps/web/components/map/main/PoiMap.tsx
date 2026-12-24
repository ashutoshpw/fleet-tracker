// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { kml } from '@tmcw/togeojson';
import type { Feature, FeatureCollection, Geometry } from 'geojson';
import { mapColors } from '@/lib/color';
import { useAsyncTask } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { usePreference } from '@/lib/preferences';
import { getMap } from '../core/map';
import { findFonts, toMapGeometry } from '../core/map-util';
import { layerTitle, useMapLayer } from '../core/useMapLayer';

type PoiFeature = Feature<Geometry | null>;
type PoiCollection = FeatureCollection<Geometry | null>;

const defaultLayer = '/api/points/kml';
const noPoints: PoiCollection = { type: 'FeatureCollection', features: [] };

const isPoint = ({ geometry }: PoiFeature): boolean =>
  geometry?.type === 'Point' || geometry?.type === 'MultiPoint';

const iconAddress = (feature: PoiFeature): string | undefined => {
  const icon: unknown = isPoint(feature) ? feature.properties?.icon : undefined;
  return typeof icon === 'string' && icon ? icon : undefined;
};

/** Icons of a KML file may be on other hosts. One that cannot be loaded is left out. */
const loadIcon = (url: string, signal: AbortSignal): Promise<HTMLImageElement | null> =>
  new Promise((resolve) => {
    const image = new Image();
    image.crossOrigin = 'anonymous';
    image.onload = () => resolve(image);
    image.onerror = () => resolve(null);
    signal.addEventListener(
      'abort',
      () => {
        image.src = '';
        resolve(null);
      },
      { once: true },
    );
    image.src = url;
  });

interface PoiIcon {
  id: string;
  height: number;
}

const resolveIcon = async (
  href: string,
  baseUrl: string,
  signal: AbortSignal,
): Promise<PoiIcon | null> => {
  const url = URL.parse(href, baseUrl)?.href;
  if (!url) {
    return null;
  }
  const map = getMap();
  const id = `poi-icon:${url}`;
  if (!map.hasImage(id)) {
    const image = await loadIcon(url, signal);
    if (!image || signal.aborted) {
      return null;
    }
    // Another file may have added it while this one was loading.
    if (!map.hasImage(id)) {
      map.addImage(id, image);
    }
  }
  return { id, height: map.getImage(id)?.data.height ?? 0 };
};

const withIcon = (feature: PoiFeature, icon: PoiIcon): PoiFeature => {
  const scale = Number(feature.properties?.['icon-scale'] ?? 1);
  return {
    ...feature,
    properties: { ...feature.properties, iconImage: icon.id, iconHeight: icon.height * scale },
  };
};

/** Points of interest: those of the account, or a KML file that is set as the `poiLayer`. */
export function PoiMap() {
  const t = useTranslation();
  const poiLayer = usePreference('poiLayer') || defaultLayer;
  const [data, setData] = useState(noPoints);

  useAsyncTask(
    async ({ signal }) => {
      const response = await fetch(poiLayer, { signal });
      if (!response.ok) {
        throw new Error(`${t('mapPoiLayer')}: HTTP ${response.status}`);
      }
      const xml = new DOMParser().parseFromString(await response.text(), 'text/xml');
      const collection: PoiCollection = {
        type: 'FeatureCollection',
        features: kml(xml).features.map((feature) => ({
          ...feature,
          geometry: feature.geometry && toMapGeometry(feature.geometry),
        })),
      };
      if (signal.aborted) {
        return;
      }
      // The points come first, because icons can take a while.
      setData(collection);

      const addresses = [...new Set(collection.features.flatMap((it) => iconAddress(it) ?? []))];
      const icons = new Map(
        await Promise.all(
          addresses.map(
            async (href) => [href, await resolveIcon(href, response.url, signal)] as const,
          ),
        ),
      );
      if (!signal.aborted && icons.size) {
        const features = collection.features.map((feature) => {
          const icon = icons.get(iconAddress(feature) ?? '');
          return icon ? withIcon(feature, icon) : feature;
        });
        setData({ ...collection, features });
      }
    },
    [poiLayer, t],
  );

  const metadata = layerTitle(t('mapPoiLayer'));
  useMapLayer({
    layers: [
      {
        key: 'fill',
        type: 'fill',
        filter: ['==', '$type', 'Polygon'],
        metadata,
        paint: {
          'fill-color': ['coalesce', ['get', 'fill'], mapColors.geometry],
          'fill-opacity': ['coalesce', ['get', 'fill-opacity'], 0.3],
        },
      },
      {
        key: 'point',
        type: 'circle',
        filter: ['all', ['==', '$type', 'Point'], ['!has', 'iconImage']],
        metadata,
        paint: {
          'circle-radius': 5,
          'circle-color': ['coalesce', ['get', 'icon-color'], mapColors.geometry],
        },
      },
      {
        key: 'line',
        type: 'line',
        metadata,
        paint: {
          'line-color': ['coalesce', ['get', 'stroke'], mapColors.geometry],
          'line-width': ['coalesce', ['get', 'stroke-width'], 2],
          'line-opacity': ['coalesce', ['get', 'stroke-opacity'], 1],
        },
      },
      {
        key: 'icon',
        type: 'symbol',
        filter: ['has', 'iconImage'],
        metadata,
        layout: {
          'icon-image': ['get', 'iconImage'],
          'icon-size': ['coalesce', ['get', 'icon-scale'], 1],
          'icon-allow-overlap': true,
        },
      },
      {
        key: 'title',
        type: 'symbol',
        metadata,
        layout: {
          'text-field': '{name}',
          'text-variable-anchor': ['bottom'],
          'text-radial-offset': [
            'case',
            ['has', 'iconHeight'],
            ['+', ['/', ['get', 'iconHeight'], 24], 0.25],
            0.5,
          ],
          'text-font': findFonts(getMap()),
          'text-size': 12,
        },
        paint: { 'text-halo-color': 'white', 'text-halo-width': 1 },
      },
    ],
    layersDeps: [t],
    data: data as FeatureCollection,
    dataDeps: [data],
  });

  return null;
}
