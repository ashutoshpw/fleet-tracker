// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.

import dayjs from 'dayjs';
import duration from 'dayjs/plugin/duration';
import localizedFormat from 'dayjs/plugin/localizedFormat';
import relativeTime from 'dayjs/plugin/relativeTime';
import type { Translate } from '../i18n/types';
import type { DeviceStatus, FleetEvent, Notification } from '../types';
import {
  altitudeFromMeters,
  altitudeUnitString,
  distanceFromMeters,
  distanceUnitString,
  speedFromKnots,
  speedUnitString,
  volumeFromLiters,
  volumeUnitString,
} from './converter';
import { prefixString } from './string-utils';

dayjs.extend(duration);
dayjs.extend(relativeTime);
dayjs.extend(localizedFormat);

type Unit = string | null | undefined;
export type StatusColor = 'success' | 'warning' | 'error' | 'neutral';

export const formatBoolean = (value: unknown, t: Translate): string =>
  t(value ? 'sharedYes' : 'sharedNo');

export const formatNumber = (value: number, precision = 1): number =>
  Number(value.toFixed(precision));

export const formatPercentage = (value: number): string => `${value}%`;

export const formatTemperature = (value: number): string => `${value.toFixed(1)}°C`;

export const formatVoltage = (value: number, t: Translate): string =>
  `${value.toFixed(2)} ${t('sharedVoltAbbreviation')}`;

export const formatEnergy = (value: number, t: Translate): string =>
  `${value.toFixed(2)} ${t('sharedKilowattHourAbbreviation')}`;

export const formatConsumption = (value: number, t: Translate): string =>
  `${value.toFixed(2)} ${t('sharedLiterPerHourAbbreviation')}`;

export type TimeFormat = 'date' | 'time' | 'minutes' | 'seconds';

export const formatTime = (
  value: string | number | Date | null | undefined,
  format: TimeFormat = 'seconds',
): string => {
  if (!value) {
    return '';
  }
  const date = dayjs(value).toDate();
  const dateOptions = { year: 'numeric', month: '2-digit', day: '2-digit' } as const;
  const minuteOptions = { hour: '2-digit', minute: '2-digit' } as const;
  const secondOptions = { ...minuteOptions, second: '2-digit' } as const;
  switch (format) {
    case 'date':
      return date.toLocaleDateString(undefined, dateOptions);
    case 'time':
      return date.toLocaleTimeString(undefined, secondOptions);
    case 'minutes':
      return date.toLocaleString(undefined, { ...dateOptions, ...minuteOptions });
    default:
      return date.toLocaleString(undefined, { ...dateOptions, ...secondOptions });
  }
};

export const formatStatus = (value: DeviceStatus, t: Translate): string =>
  t(prefixString('deviceStatus', value));

/** One alarm key, or several separated by commas. */
export const formatAlarm = (value: unknown, t: Translate): string =>
  value
    ? String(value)
        .split(',')
        .map((alarm) => t(prefixString('alarm', alarm)))
        .join(', ')
    : '';

const courseArrows = ['↑', '↗', '→', '↘', '↓', '↙', '←', '↖'];

export const formatCourse = (value: number): string => {
  let normalized = (value + 45 / 2) % 360;
  if (normalized < 0) {
    normalized += 360;
  }
  return courseArrows[Math.floor(normalized / 45)] ?? '';
};

export const formatDistance = (value: number, unit: Unit, t: Translate): string =>
  `${distanceFromMeters(value, unit).toFixed(2)} ${distanceUnitString(unit, t)}`;

export const formatAltitude = (value: number, unit: Unit, t: Translate): string =>
  `${altitudeFromMeters(value, unit).toFixed(2)} ${altitudeUnitString(unit, t)}`;

export const formatSpeed = (value: number, unit: Unit, t: Translate): string =>
  `${speedFromKnots(value, unit).toFixed(2)} ${speedUnitString(unit, t)}`;

export const formatVolume = (value: number, unit: Unit, t: Translate): string =>
  `${volumeFromLiters(value, unit).toFixed(2)} ${volumeUnitString(unit, t)}`;

/** Milliseconds as hours and minutes. */
export const formatNumericHours = (value: number, t: Translate): string => {
  const hours = Math.floor(value / 3600000);
  const minutes = Math.floor((value % 3600000) / 60000);
  return `${hours} ${t('sharedHourAbbreviation')} ${minutes} ${t('sharedMinuteAbbreviation')}`;
};

export const formatCoordinate = (
  key: 'latitude' | 'longitude',
  value: number,
  unit?: Unit,
): string => {
  const hemisphere = key === 'latitude' ? (value >= 0 ? 'N' : 'S') : value >= 0 ? 'E' : 'W';
  switch (unit) {
    case 'ddm': {
      const thousandths = Math.round(Math.abs(value) * 60000);
      const degrees = Math.floor(thousandths / 60000);
      const minutes = (thousandths % 60000) / 1000;
      return `${degrees}° ${minutes.toFixed(3)}' ${hemisphere}`;
    }
    case 'dms': {
      const total = Math.round(Math.abs(value) * 3600);
      const degrees = Math.floor(total / 3600);
      const minutes = Math.floor((total % 3600) / 60);
      return `${degrees}° ${minutes}' ${total % 60}" ${hemisphere}`;
    }
    default:
      return `${value.toFixed(5)}°`;
  }
};

export interface AddressSource {
  address?: string | null;
  latitude: number;
  longitude: number;
}

export const formatAddress = (position: AddressSource, unit?: Unit): string =>
  position.address ||
  `${formatCoordinate('latitude', position.latitude, unit)}, ${formatCoordinate('longitude', position.longitude, unit)}`;

export const getStatusColor = (status: DeviceStatus | string | null | undefined): StatusColor => {
  switch (status) {
    case 'online':
      return 'success';
    case 'offline':
      return 'error';
    default:
      return 'neutral';
  }
};

export const getBatteryStatus = (batteryLevel: number): StatusColor => {
  if (batteryLevel >= 70) {
    return 'success';
  }
  return batteryLevel > 30 ? 'warning' : 'error';
};

export const formatNotificationTitle = (
  t: Translate,
  notification: Pick<Notification, 'id' | 'description' | 'type' | 'attributes'>,
  includeId = false,
): string => {
  if (notification.description) {
    return notification.description;
  }
  let title = t(prefixString('event', notification.type));
  if (notification.type === 'alarm' && notification.attributes.alarms) {
    const alarms = String(notification.attributes.alarms).split(',');
    title += alarms.length > 1 ? ` (${alarms.length})` : ` ${formatAlarm(alarms[0], t)}`;
  }
  return includeId ? `${title} [${notification.id}]` : title;
};

/** The type of an event, with the alarm if it is one. */
export const formatEventTitle = (
  t: Translate,
  { id, type, attributes }: Pick<FleetEvent, 'id' | 'type' | 'attributes'>,
): string =>
  formatNotificationTitle(t, {
    id,
    type,
    description: null,
    attributes: { alarms: attributes.alarm },
  });
