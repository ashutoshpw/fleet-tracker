// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.

import type { Translate } from '../i18n/types';

type Unit = string | null | undefined;

const roundFloat = (value: number): number => Number(value.toPrecision(12));

const speedFactor = (unit: Unit): number => {
  switch (unit) {
    case 'kmh':
      return 1.852;
    case 'mph':
      return 1852 / 1609.344;
    default:
      return 1;
  }
};

export const speedUnitString = (unit: Unit, t: Translate): string => {
  switch (unit) {
    case 'kmh':
      return t('sharedKmh');
    case 'mph':
      return t('sharedMph');
    default:
      return t('sharedKn');
  }
};

export const speedFromKnots = (value: number, unit?: Unit): number =>
  roundFloat(value * speedFactor(unit));

export const speedToKnots = (value: number, unit?: Unit): number => value / speedFactor(unit);

const distanceFactor = (unit: Unit): number => {
  switch (unit) {
    case 'mi':
      return 1 / 1609.344;
    case 'nmi':
      return 1 / 1852;
    default:
      return 0.001;
  }
};

export const distanceUnitString = (unit: Unit, t: Translate): string => {
  switch (unit) {
    case 'mi':
      return t('sharedMi');
    case 'nmi':
      return t('sharedNmi');
    default:
      return t('sharedKm');
  }
};

export const distanceFromMeters = (value: number, unit?: Unit): number =>
  roundFloat(value * distanceFactor(unit));

export const distanceToMeters = (value: number, unit?: Unit): number =>
  value / distanceFactor(unit);

const altitudeFactor = (unit: Unit): number => (unit === 'ft' ? 1 / 0.3048 : 1);

export const altitudeUnitString = (unit: Unit, t: Translate): string =>
  t(unit === 'ft' ? 'sharedFeet' : 'sharedMeters');

export const altitudeFromMeters = (value: number, unit?: Unit): number =>
  roundFloat(value * altitudeFactor(unit));

export const altitudeToMeters = (value: number, unit?: Unit): number =>
  value / altitudeFactor(unit);

const litersPerUnit = (unit: Unit): number => {
  switch (unit) {
    case 'impGal':
      return 4.54609;
    case 'usGal':
      return 3.785411784;
    default:
      return 1;
  }
};

export const volumeUnitString = (unit: Unit, t: Translate): string =>
  t(unit === 'impGal' || unit === 'usGal' ? 'sharedGallonAbbreviation' : 'sharedLiterAbbreviation');

export const volumeFromLiters = (value: number, unit?: Unit): number =>
  roundFloat(value / litersPerUnit(unit));

export const volumeToLiters = (value: number, unit?: Unit): number => value * litersPerUnit(unit);
