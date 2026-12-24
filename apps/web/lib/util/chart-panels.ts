// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import type { AttributeDefinitions } from '../attributes/types';
import type { Translate } from '../i18n/types';
import type { Position } from '../types';
import { attributeFromRaw, attributeUnitString, type AttributeUnits } from './attribute-units';
import { speedToKnots } from './converter';

export interface ChartSeries {
  key: string;
  name: string;
  values: (number | null)[];
}

/** Series that can share an axis, because they have the same unit. */
export interface ChartPanel {
  key: string;
  unit: string;
  series: ChartSeries[];
}

const rawValue = (position: Position, key: string): number | null => {
  // Attributes win over fields of the position with the same name.
  const value = position.attributes[key] ?? position[key as keyof Position];
  if (typeof value !== 'number') {
    return null;
  }
  return key === 'obdSpeed' ? speedToKnots(value, 'kmh') : value;
};

/** Every value of the positions that is a number: the known ones first, in their usual order. */
export const findChartTypes = (
  positions: readonly Position[],
  definitions: AttributeDefinitions,
): string[] => {
  const keys = new Set<string>();
  positions.forEach((position) => {
    Object.entries({ ...position, ...position.attributes }).forEach(([key, value]) => {
      if (typeof value === 'number' && key !== 'id' && key !== 'deviceId') {
        keys.add(key);
      }
    });
  });
  const known = Object.keys(definitions).filter((key) => keys.has(key));
  return [...new Set([...known, ...keys])];
};

interface Options {
  positions: readonly Position[];
  types: readonly string[];
  definitions: AttributeDefinitions;
  units: AttributeUnits;
  t: Translate;
}

/** The chosen values in the user's units. Values without a known unit get a panel of their own. */
export const toChartPanels = ({
  positions,
  types,
  definitions,
  units,
  t,
}: Options): ChartPanel[] => {
  const panels = new Map<string, ChartPanel>();
  types.forEach((key) => {
    const dataType = definitions[key]?.dataType;
    const unit = attributeUnitString(dataType, units, t) ?? '';
    const values = positions.map((position) => {
      const value = attributeFromRaw(rawValue(position, key), dataType, units);
      return typeof value === 'number' ? value : null;
    });
    const panelKey = unit ? `unit:${unit}` : key;
    const panel = panels.get(panelKey) ?? { key: panelKey, unit, series: [] };
    panel.series.push({ key, name: definitions[key]?.name ?? key, values });
    panels.set(panelKey, panel);
  });
  return [...panels.values()];
};
