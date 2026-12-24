// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.

import type { Translate } from '../i18n/types';
import type { AttributeValue } from '../types';
import type { DataType } from '../attributes/types';
import {
  altitudeFromMeters,
  altitudeToMeters,
  altitudeUnitString,
  distanceFromMeters,
  distanceToMeters,
  distanceUnitString,
  speedFromKnots,
  speedToKnots,
  speedUnitString,
  volumeFromLiters,
  volumeToLiters,
  volumeUnitString,
} from './converter';

export interface AttributeUnits {
  altitudeUnit?: string;
  distanceUnit?: string;
  speedUnit?: string;
  volumeUnit?: string;
}

interface Conversion {
  from?: (value: number, unit?: string) => number;
  to?: (value: number, unit?: string) => number;
  unit?: (unit: string | undefined, t: Translate) => string;
}

const conversions: Partial<Record<DataType, Conversion>> = {
  altitude: { from: altitudeFromMeters, to: altitudeToMeters, unit: altitudeUnitString },
  distance: { from: distanceFromMeters, to: distanceToMeters, unit: distanceUnitString },
  speed: { from: speedFromKnots, to: speedToKnots, unit: speedUnitString },
  volume: { from: volumeFromLiters, to: volumeToLiters, unit: volumeUnitString },
  hours: {
    from: (value) => value / 3600000,
    to: (value) => value * 3600000,
    unit: (_, t) => t('sharedHours'),
  },
  voltage: { unit: (_, t) => t('sharedVoltAbbreviation') },
  energy: { unit: (_, t) => t('sharedKilowattHourAbbreviation') },
  percentage: { unit: () => '%' },
};

const conversionOf = (dataType?: DataType) => (dataType ? conversions[dataType] : undefined);

const unitOf = (dataType: DataType | undefined, units: AttributeUnits): string | undefined =>
  units[`${dataType}Unit` as keyof AttributeUnits];

/** Converts a stored value to the unit that the user has chosen. */
export const attributeFromRaw = (
  value: AttributeValue,
  dataType: DataType | undefined,
  units: AttributeUnits,
): AttributeValue => {
  const from = conversionOf(dataType)?.from;
  return value != null && from ? from(Number(value), unitOf(dataType, units)) : value;
};

/** Converts a value in the user's unit back to the unit that is stored. */
export const attributeToRaw = (
  value: AttributeValue,
  dataType: DataType | undefined,
  units: AttributeUnits,
): AttributeValue => {
  const to = conversionOf(dataType)?.to;
  return value != null && to ? to(Number(value), unitOf(dataType, units)) : value;
};

export const attributeUnitString = (
  dataType: DataType | undefined,
  units: AttributeUnits,
  t: Translate,
): string | undefined => conversionOf(dataType)?.unit?.(unitOf(dataType, units), t);

export const formatAttributeNumber = (
  value: AttributeValue,
  dataType: DataType | undefined,
  units: AttributeUnits,
): AttributeValue => {
  const converted = attributeFromRaw(value, dataType, units);
  return typeof converted === 'number' && conversionOf(dataType)?.from && dataType !== 'hours'
    ? converted.toFixed(2)
    : converted;
};
