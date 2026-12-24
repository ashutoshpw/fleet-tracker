// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import type { Translate } from '../i18n/types';
import type { FleetEvent } from '../types';
import { formatAlarm, formatNumber, formatSpeed } from './formatter';

/** What there is to say about an event besides its type, as text. For media it is the file name. */
export const formatEventData = (
  { type, attributes }: Pick<FleetEvent, 'type' | 'attributes'>,
  { speedUnit, t }: { speedUnit?: string; t: Translate },
): string => {
  switch (type) {
    case 'alarm':
      return formatAlarm(attributes.alarm, t);
    case 'deviceOverspeed':
      return formatSpeed(Number(attributes.speed ?? 0), speedUnit, t);
    case 'driverChanged':
      return String(attributes.driverUniqueId ?? '');
    case 'deviceFuelDrop':
    case 'deviceFuelIncrease':
      return String(
        formatNumber(Math.abs(Number(attributes.after ?? 0) - Number(attributes.before ?? 0))),
      );
    case 'media':
      return String(attributes.file ?? '');
    case 'commandResult':
      return String(attributes.result ?? '');
    default:
      return '';
  }
};
