// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useEffect, useId, type DependencyList } from 'react';
import type { GeoJSON } from 'geojson';
import type {
  GeoJSONSource,
  GeoJSONSourceSpecification,
  LayerSpecification,
  MapLayerMouseEvent,
} from 'maplibre-gl';
import { getMap } from './map';

type DistributiveOmit<T, K extends PropertyKey> = T extends unknown ? Omit<T, K> : never;

export type MapLayer = DistributiveOmit<LayerSpecification, 'id' | 'source'> & {
  /** Needed when there is more than one layer. */
  key?: string;
  on?: Partial<Record<'click' | 'mouseenter' | 'mouseleave', (event: MapLayerMouseEvent) => void>>;
};

/** Layers with this metadata can be hidden in the map's layer menu, under the given title. */
export const layerTitle = (title: string) => ({ 'fleet:title': title });

interface Options {
  /** Options of the GeoJSON source, such as clustering. */
  source?: Partial<Omit<GeoJSONSourceSpecification, 'type' | 'data'>>;
  layers: MapLayer[];
  /** The source and layers are made again when these change. */
  layersDeps: DependencyList;
  data: GeoJSON;
  /** Only the data is replaced when these change. */
  dataDeps: DependencyList;
}

/** Shows data on the map for as long as the component is there. */
export const useMapLayer = ({ source, layers, layersDeps, data, dataDeps }: Options): void => {
  const id = useId();

  useEffect(() => {
    const map = getMap();
    const added = layers.map(({ on, key, ...spec }) => ({
      layerId: key ? `${id}-${key}` : id,
      listeners: Object.entries(on ?? {}) as ['click', (event: MapLayerMouseEvent) => void][],
      spec,
    }));

    map.addSource(id, { type: 'geojson', data, ...source });
    added.forEach(({ layerId, listeners, spec }) => {
      map.addLayer({ ...spec, id: layerId, source: id } as LayerSpecification);
      listeners.forEach(([type, listener]) => map.on(type, layerId, listener));
    });

    return () => {
      added.forEach(({ layerId, listeners }) => {
        listeners.forEach(([type, listener]) => map.off(type, layerId, listener));
        // A change of the map style has removed them already.
        if (map.getLayer(layerId)) {
          map.removeLayer(layerId);
        }
      });
      if (map.getSource(id)) {
        map.removeSource(id);
      }
    };
    // Layers and data are new objects on every render, so the caller says what they depend on.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, ...layersDeps]);

  useEffect(() => {
    getMap().getSource<GeoJSONSource>(id)?.setData(data);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, ...dataDeps]);
};
