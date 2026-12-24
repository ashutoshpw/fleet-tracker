/** The part of the library that Fleet uses. It has no types of its own. */
declare module '@mapbox/mapbox-gl-draw' {
  import type { Feature, FeatureCollection, Geometry } from 'geojson';
  import type { IControl, LayerSpecification, Map } from 'maplibre-gl';

  type DistributiveOmit<T, K extends PropertyKey> = T extends unknown ? Omit<T, K> : never;

  export type DrawMode =
    'simple_select' | 'direct_select' | 'draw_point' | 'draw_line_string' | 'draw_polygon';

  /** Events that the library fires on the map. */
  export interface DrawEvents {
    'draw.create': { features: Feature<Geometry>[] };
    'draw.update': { features: Feature<Geometry>[]; action: string };
    'draw.delete': { features: Feature<Geometry>[] };
    'draw.selectionchange': { features: Feature<Geometry>[] };
    'draw.modechange': { mode: DrawMode };
    'draw.render': object;
  }

  export interface DrawOptions {
    displayControlsDefault?: boolean;
    boxSelect?: boolean;
    /** Puts the properties of features on the layers, with `user_` in front. */
    userProperties?: boolean;
    styles?: DistributiveOmit<LayerSpecification, 'source'>[];
  }

  export default class MapboxDraw implements IControl {
    static constants: { classes: Record<string, string> };

    constructor(options?: DrawOptions);
    onAdd(map: Map): HTMLElement;
    onRemove(map: Map): void;
    set(features: FeatureCollection): string[];
    changeMode(mode: 'simple_select' | 'draw_line_string' | 'draw_polygon'): this;
    getMode(): DrawMode;
    trash(): this;
  }
}
