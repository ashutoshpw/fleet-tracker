// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useMemo } from 'react';
import type { RasterSourceSpecification } from 'maplibre-gl';
import { useTranslation } from '@/lib/i18n/provider';
import { useAttributePreference } from '@/lib/preferences';
import { useSessionStore } from '@/store';

export interface MapOverlayDefinition {
  id: string;
  title: string;
  source: RasterSourceSpecification;
  /** False while the key that the provider needs is missing. */
  available: boolean;
  /** The user or server attribute that holds the provider's key. */
  attribute?: string;
}

const rasterSource = (tiles: string[], maxZoom?: number): RasterSourceSpecification => ({
  type: 'raster',
  tiles,
  tileSize: 256,
  ...(maxZoom !== undefined && { maxzoom: maxZoom }),
});

/** Every overlay that Fleet knows. The user chooses the active ones (`selectedMapOverlay`). */
export const useMapOverlays = (): MapOverlayDefinition[] => {
  const t = useTranslation();

  const googleKey = useAttributePreference('googleKey');
  const openWeatherKey = useAttributePreference('openWeatherKey');
  const tomTomKey = useAttributePreference('tomTomKey');
  const hereKey = useAttributePreference('hereKey');
  const customOverlayUrl = useSessionStore((state) => state.server?.overlayUrl);

  return useMemo<MapOverlayDefinition[]>(() => {
    const openWeather = (id: string, title: string, layer: string): MapOverlayDefinition => ({
      id,
      title,
      source: rasterSource(
        [`https://tile.openweathermap.org/map/${layer}/{z}/{x}/{y}.png?appid=${openWeatherKey}`],
        18,
      ),
      available: Boolean(openWeatherKey),
      attribute: 'openWeatherKey',
    });
    const tomTom = (id: string, title: string, path: string): MapOverlayDefinition => ({
      id,
      title,
      source: rasterSource(
        [`https://api.tomtom.com/traffic/map/4/tile/${path}/{z}/{x}/{y}.png?key=${tomTomKey}`],
        22,
      ),
      available: Boolean(tomTomKey),
      attribute: 'tomTomKey',
    });

    return [
      {
        id: 'googleTraffic',
        title: t('mapGoogleTraffic'),
        source: rasterSource(
          [`google://satellite/{z}/{x}/{y}?key=${googleKey}&layerType=layerTraffic&overlay=true`],
          20,
        ),
        available: Boolean(googleKey),
        attribute: 'googleKey',
      },
      {
        id: 'autoNaviLabels',
        title: t('mapAutoNavi'),
        source: rasterSource(
          [1, 2, 3, 4].map(
            (i) => `https://webst0${i}.is.autonavi.com/appmaptile?style=8&x={x}&y={y}&z={z}`,
          ),
          18,
        ),
        available: true,
      },
      {
        id: 'openSeaMap',
        title: t('mapOpenSeaMap'),
        source: rasterSource(['https://tiles.openseamap.org/seamark/{z}/{x}/{y}.png'], 18),
        available: true,
      },
      {
        id: 'openRailwayMap',
        title: t('mapOpenRailwayMap'),
        source: rasterSource(['https://tiles.openrailwaymap.org/standard/{z}/{x}/{y}.png'], 19),
        available: true,
      },
      openWeather('openWeatherClouds', t('mapOpenWeatherClouds'), 'clouds_new'),
      openWeather(
        'openWeatherPrecipitation',
        t('mapOpenWeatherPrecipitation'),
        'precipitation_new',
      ),
      openWeather('openWeatherPressure', t('mapOpenWeatherPressure'), 'pressure_new'),
      openWeather('openWeatherWind', t('mapOpenWeatherWind'), 'wind_new'),
      openWeather('openWeatherTemperature', t('mapOpenWeatherTemperature'), 'temp_new'),
      tomTom('tomTomFlow', t('mapTomTomFlow'), 'flow/absolute'),
      tomTom('tomTomIncidents', t('mapTomTomIncidents'), 'incidents/s3'),
      {
        id: 'hereFlow',
        title: t('mapHereFlow'),
        source: rasterSource(
          [1, 2, 3, 4].map(
            (i) =>
              `https://${i}.traffic.maps.ls.hereapi.com/maptile/2.1/flowtile/newest/normal.day/{z}/{x}/{y}/256/png8?apiKey=${hereKey}`,
          ),
          20,
        ),
        available: Boolean(hereKey),
        attribute: 'hereKey',
      },
      {
        id: 'custom',
        title: t('mapOverlayCustom'),
        source: rasterSource(customOverlayUrl ? [customOverlayUrl] : []),
        available: Boolean(customOverlayUrl),
      },
    ];
  }, [t, googleKey, openWeatherKey, tomTomKey, hereKey, customOverlayUrl]);
};
