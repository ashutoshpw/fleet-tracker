// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { addProtocol, Map as MapLibreMap, setWorkerUrl, type ControlPosition } from 'maplibre-gl';
import { googleProtocol } from 'maplibre-google-maps';
import { Protocol } from 'pmtiles';
import { create } from 'zustand';
import type { Direction } from '@/lib/i18n/languages';

/**
 * One map for the whole app. Creating a map is slow and browsers limit how many can exist, so the
 * same one moves from page to page. `MapView` puts it on screen.
 */
let instance: { map: MapLibreMap; element: HTMLDivElement } | null = null;

const createMap = () => {
  setWorkerUrl('/vendor/maplibre-gl-worker.mjs');
  addProtocol('google', googleProtocol);
  addProtocol('pmtiles', new Protocol().tile);

  const element = document.createElement('div');
  element.style.width = '100%';
  element.style.height = '100%';
  return { element, map: new MapLibreMap({ container: element, attributionControl: false }) };
};

/** The map. Only call it in the browser, in effects or below a `MapView`. */
export const getMap = (): MapLibreMap => {
  instance ??= createMap();
  return instance.map;
};

export const getMapElement = (): HTMLDivElement => {
  instance ??= createMap();
  return instance.element;
};

/** Chinese providers draw on a shifted grid, called GCJ-02. Everything else is WGS 84. */
export type CoordinateSystem = 'gcj02';

interface MapState {
  /** True once a style has loaded and layers can be added. */
  ready: boolean;
  coordinateSystem: CoordinateSystem | null;
}

export const useMapStore = create<MapState>()(() => ({ ready: false, coordinateSystem: null }));

export const useMapReady = (): boolean => useMapStore((state) => state.ready);

/** Turns the reading direction into the left and right that MapLibre knows. */
export const controlPosition = (
  vertical: 'top' | 'bottom',
  side: 'start' | 'end',
  direction: Direction,
): ControlPosition => {
  const left = (side === 'start') === (direction === 'ltr');
  return `${vertical}-${left ? 'left' : 'right'}`;
};
