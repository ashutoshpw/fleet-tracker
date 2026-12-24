import { afterEach, mock, spyOn } from 'bun:test';
import type { ReactElement } from 'react';
import { act, cleanup } from '@testing-library/react';
import {
  validateStyleMin,
  type SourceSpecification,
  type StyleSpecification,
} from '@maplibre/maplibre-gl-style-spec';
import type { GeoJSON } from 'geojson';
import { AttributionControl, GeolocateControl, NavigationControl, ScaleControl } from 'maplibre-gl';
import * as mapModule from '@/components/map/core/map';
import * as mapImages from '@/components/map/core/map-images';
import { renderScreen } from './render';

interface Control {
  onAdd: (map: unknown) => HTMLElement;
  onRemove: (map: unknown) => void;
}
const isBuiltIn = (control: object) =>
  [AttributionControl, GeolocateControl, NavigationControl, ScaleControl].some(
    (type) => control instanceof type,
  );

type Listener = (event: object) => void;
type Layer = StyleSpecification['layers'][number];
type Source = SourceSpecification & { data?: GeoJSON };

/**
 * Remembers what the app puts on the map, because WebGL is not there in tests. `check` runs
 * MapLibre's own validation on it, so that a mistake in a filter or a colour is found.
 */
const createFakeMap = () => {
  const container = document.createElement('div');
  container.innerHTML =
    '<div class="maplibregl-ctrl-top-left"></div><div class="maplibregl-ctrl-bottom-left"></div>';
  const canvas = document.createElement('canvas');
  Object.defineProperties(canvas, { clientWidth: { value: 1000 }, clientHeight: { value: 800 } });
  const layers: Layer[] = [];
  const sources = new Map<string, Source>();
  const listeners = new Map<string, Set<Listener>>();
  const images = new Map<string, unknown>();
  const moves: [string, unknown][] = [];
  const move = (name: string) => (options: unknown, more?: unknown) => {
    moves.push([name, more ? [options, more] : options]);
  };
  const keyOf = (type: string, layer: string | Listener) =>
    typeof layer === 'string' ? `${type}:${layer}` : type;

  const handler = { enable: () => undefined, disable: () => undefined, isEnabled: () => true };
  const fire = (type: string, event: object) =>
    [...(listeners.get(type) ?? [])].forEach((listener) => listener(event));

  const map = {
    getContainer: () => container,
    getCanvas: () => canvas,
    getZoom: () => 3,
    getStyle: () => ({ version: 8, glyphs: 'https://x/{fontstack}/{range}', layers, sources: {} }),
    addSource: (id: string, source: Source) => sources.set(id, source),
    getSource: (id: string) => {
      const source = sources.get(id);
      return (
        source && { setData: (data: GeoJSON) => sources.set(id, { ...source, data } as never) }
      );
    },
    removeSource: (id: string) => sources.delete(id),
    addLayer: (layer: Layer) => layers.push(layer),
    getLayer: (id: string) => layers.find((layer) => layer.id === id),
    removeLayer: (id: string) => {
      layers.splice(
        layers.findIndex((layer) => layer.id === id),
        1,
      );
    },
    on: (type: string, layer: string | Listener, listener?: Listener) => {
      const key = keyOf(type, layer);
      listeners.set(key, (listeners.get(key) ?? new Set()).add(listener ?? (layer as Listener)));
    },
    off: (type: string, layer: string | Listener, listener?: Listener) =>
      listeners.get(keyOf(type, layer))?.delete(listener ?? (layer as Listener)),
    // MapLibre's own controls need a real map.
    addControl: (control: Control) => {
      if (!isBuiltIn(control)) {
        container.appendChild(control.onAdd(map));
      }
    },
    removeControl: (control: Control) => {
      if (!isBuiltIn(control)) {
        control.onRemove(map);
      }
    },
    loaded: () => true,
    boxZoom: handler,
    doubleClickZoom: handler,
    dragPan: handler,
    dragRotate: handler,
    scrollZoom: handler,
    touchZoomRotate: handler,
    keyboard: handler,
    fire: (type: string, event: object) => fire(type, event),
    setTransformRequest: () => undefined,
    setMaxZoom: () => undefined,
    resize: () => undefined,
    once: (type: string, listener: Listener) => map.on(type, listener),
    setStyle: () => {
      layers.length = 0;
      sources.clear();
      queueMicrotask(() => fire('style.load', {}));
    },
    hasImage: (id: string) => images.has(id),
    addImage: (id: string, image: unknown) => images.set(id, image),
    getImage: () => ({ data: { height: 32 } }),
    project: ([x, y]: [number, number]) => ({
      dist: (point: { x: number; y: number }) => Math.hypot(x - point.x, y - point.y),
    }),
    setPadding: () => undefined,
    jumpTo: move('jumpTo'),
    easeTo: move('easeTo'),
    fitBounds: move('fitBounds'),
  };

  return {
    map,
    container,
    canvas,
    layers,
    moves,
    allData: () => [...sources.values()].map((source) => source.data),
    fire: (type: string, event: object) => act(() => fire(type, event)),
    listenerCount: () => [...listeners.values()].reduce((sum, set) => sum + set.size, 0),
    /** The mistakes that MapLibre finds in the sources and layers. */
    check: () =>
      validateStyleMin({
        version: 8,
        glyphs: 'https://x/{fontstack}/{range}',
        sources: Object.fromEntries(
          [...sources].map(([id, source]) => [id.replaceAll(/[^\w-]/g, ''), source]),
        ),
        layers: layers.map((layer) => ({
          ...layer,
          ...('source' in layer && { source: String(layer.source).replaceAll(/[^\w-]/g, '') }),
        })) as Layer[],
      }).map((error) => error.message),
  };
};

/** From now on until the end of the test, the app draws on a fake map. */
export const installFakeMap = () => {
  const fake = createFakeMap();
  spyOn(mapModule, 'getMap').mockReturnValue(fake.map as never);
  spyOn(mapModule, 'getMapElement').mockReturnValue(fake.container as never);
  // Pictures do not load here.
  spyOn(mapImages, 'addMapImages').mockResolvedValue(undefined);
  return fake;
};

const containers: HTMLElement[] = [];
afterEach(() => {
  // First, because layers take themselves off the map.
  cleanup();
  mock.restore();
  containers.splice(0).forEach((container) => container.remove());
});

/** Renders map layers and controls on a fake map, and waits until they are there. */
export const renderOnMap = async (
  content: ReactElement,
  options?: Parameters<typeof renderScreen>[1],
) => {
  const fake = installFakeMap();
  document.body.appendChild(fake.container);
  containers.push(fake.container);
  const result = renderScreen(
    <>
      <span data-testid="map-ready" />
      {content}
    </>,
    options,
  );
  await result.findByTestId('map-ready');
  // Layers are added in effects.
  await act(async () => undefined);
  return { ...fake, unmount: result.unmount };
};
