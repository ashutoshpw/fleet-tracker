// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import Link from 'next/link';
import { SettingsIcon } from 'lucide-react';
import { usePositionAttributes } from '@/lib/attributes/usePositionAttributes';
import type { AttributeDefinitions } from '@/lib/attributes/types';
import { useTranslation } from '@/lib/i18n/provider';
import type { Translate } from '@/lib/i18n/types';
import { useDeviceReadonly } from '@/lib/permissions';
import { useAttributeUnits, usePreference } from '@/lib/preferences';
import type { Position } from '@/lib/types';
import type { AttributeUnits } from '@/lib/util/attribute-units';
import { speedToKnots } from '@/lib/util/converter';
import {
  formatAlarm,
  formatAltitude,
  formatBoolean,
  formatConsumption,
  formatCoordinate,
  formatCourse,
  formatDistance,
  formatEnergy,
  formatNumber,
  formatNumericHours,
  formatPercentage,
  formatSpeed,
  formatTemperature,
  formatTime,
  formatVoltage,
  formatVolume,
} from '@/lib/util/formatter';
import { mediaUrl } from '@/lib/util/media-url';
import { useDevicesStore } from '@/store';
import { AddressValue, DriverValue, GeofencesValue } from './values';

interface FormatContext {
  t: Translate;
  units: AttributeUnits;
  coordinateFormat?: string;
  definitions: AttributeDefinitions;
}

/** One value of a position as text, for example `52.10 km/h` for `speed`. */
export const formatPositionValue = (
  key: string,
  value: unknown,
  { t, units, coordinateFormat, definitions }: FormatContext,
): string => {
  if (key === 'fixTime' || key === 'deviceTime' || key === 'serverTime') {
    return formatTime(String(value), 'seconds');
  }
  if (key === 'alarm') {
    return formatAlarm(value, t);
  }
  if (typeof value === 'boolean') {
    return formatBoolean(value, t);
  }
  if (typeof value !== 'number') {
    return value == null ? '' : String(value);
  }
  switch (key) {
    case 'latitude':
    case 'longitude':
      return formatCoordinate(key, value, coordinateFormat);
    case 'obdSpeed':
      return formatSpeed(speedToKnots(value, 'kmh'), units.speedUnit, t);
    case 'course':
      return formatCourse(value);
    case 'fuelConsumption':
      return formatConsumption(value, t);
    case 'coolantTemp':
      return formatTemperature(value);
    default:
  }
  switch (definitions[key]?.dataType) {
    case 'altitude':
      return formatAltitude(value, units.altitudeUnit, t);
    case 'speed':
      return formatSpeed(value, units.speedUnit, t);
    case 'distance':
      return formatDistance(value, units.distanceUnit, t);
    case 'voltage':
      return formatVoltage(value, t);
    case 'energy':
      return formatEnergy(value, t);
    case 'percentage':
      return formatPercentage(value);
    case 'volume':
      return formatVolume(value, units.volumeUnit, t);
    case 'hours':
      return formatNumericHours(value, t);
    default:
      return String(formatNumber(value));
  }
};

type Props = { position: Position } & (
  | { /** A field of the position itself. */ property: string; attribute?: undefined }
  | { /** A key in the position's attributes. */ attribute: string; property?: undefined }
);

/** Shows one value of a position in the user's units, with a link where there is more to see. */
export function PositionValue({ position, property, attribute }: Props) {
  const t = useTranslation();
  const deviceReadonly = useDeviceReadonly();
  const definitions = usePositionAttributes(t);
  const units = useAttributeUnits();
  const coordinateFormat = usePreference('coordinateFormat');
  const uniqueId = useDevicesStore((state) => state.items[position.deviceId]?.uniqueId);

  const key = property ?? attribute;
  const value: unknown =
    property !== undefined ? position[property as keyof Position] : position.attributes[attribute];

  if (key === 'address') {
    return (
      <AddressValue
        latitude={position.latitude}
        longitude={position.longitude}
        originalAddress={value as string | null}
      />
    );
  }
  if (value === null || value === undefined) {
    return '';
  }

  const text = () => formatPositionValue(key, value, { t, units, coordinateFormat, definitions });

  switch (key) {
    case 'image':
    case 'video':
    case 'audio':
      return uniqueId ? (
        <a
          className="text-primary hover:underline"
          href={mediaUrl(uniqueId, String(value))}
          target="_blank"
          rel="noreferrer"
        >
          {String(value)}
        </a>
      ) : (
        String(value)
      );
    case 'totalDistance':
    case 'hours':
      return (
        <span className="inline-flex items-center gap-1.5">
          {text()}
          {!deviceReadonly && (
            <Link
              href={`/settings/accumulators/${position.deviceId}`}
              aria-label={t('sharedDeviceAccumulators')}
              className="text-muted-foreground hover:text-foreground"
            >
              <SettingsIcon className="size-3.5" />
            </Link>
          )}
        </span>
      );
    case 'network':
      return (
        <Link className="text-primary hover:underline" href={`/network/${position.id}`}>
          {t('sharedInfoTitle')}
        </Link>
      );
    case 'geofenceIds':
      return <GeofencesValue geofenceIds={value as number[]} />;
    case 'driverUniqueId':
      return <DriverValue driverUniqueId={String(value)} />;
    default:
      return text();
  }
}
