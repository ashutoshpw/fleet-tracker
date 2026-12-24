// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { memo, type ReactNode } from 'react';
import dayjs from 'dayjs';
import {
  BatteryChargingIcon,
  BatteryFullIcon,
  BatteryLowIcon,
  BatteryMediumIcon,
  PowerIcon,
  TriangleAlertIcon,
  type LucideIcon,
} from 'lucide-react';
import { DriverValue, GeofencesValue } from '@/components/common/values';
import { mapIconKey, mapIcons, svgToUrl } from '@/components/map/core/map-images';
import { useTranslation } from '@/lib/i18n/provider';
import { useAdministrator } from '@/lib/permissions';
import { useAttributePreference } from '@/lib/preferences';
import type { Device, Position } from '@/lib/types';
import {
  formatAlarm,
  formatBoolean,
  formatPercentage,
  formatStatus,
  getStatusColor,
  type StatusColor,
} from '@/lib/util/formatter';
import { mediaUrl } from '@/lib/util/media-url';
import { cn } from '@/lib/utils';
import { devicesActions, useDevicesStore, useSessionStore } from '@/store';
import { MotionBar } from './MotionBar';

/** Pixels, for the list that positions the rows. */
export const deviceRowHeight = 60;

const textColors: Record<StatusColor, string> = {
  success: 'text-success',
  warning: 'text-warning',
  error: 'text-destructive',
  neutral: 'text-muted-foreground',
};

const categoryIcons = Object.fromEntries(
  Object.entries(mapIcons).map(([key, svg]) => [key, `url("${svgToUrl(svg)}")`]),
);

function DeviceImage({ device }: { device: Device }) {
  const image = device.attributes.deviceIcon;
  return (
    <span className="flex size-9 shrink-0 items-center justify-center rounded-full bg-muted text-muted-foreground">
      {image ? (
        // Served by the API, so there is nothing for next/image to optimise.
        // eslint-disable-next-line @next/next/no-img-element
        <img
          src={mediaUrl(device.uniqueId, String(image))}
          alt=""
          className="size-6 object-contain"
        />
      ) : (
        <span
          aria-hidden
          className="size-5 bg-current mask-contain mask-center mask-no-repeat"
          style={{ maskImage: categoryIcons[mapIconKey(device.category)] }}
        />
      )}
    </span>
  );
}

interface StateIconProps {
  icon: LucideIcon;
  color: StatusColor;
  label: string;
}

const StateIcon = ({ icon: Icon, color, label }: StateIconProps) => (
  <span role="img" aria-label={label} title={label} className={textColors[color]}>
    <Icon className="size-4.5" aria-hidden />
  </span>
);

const batteryLook = (level: number): { icon: LucideIcon; color: StatusColor } => {
  if (level > 70) {
    return { icon: BatteryFullIcon, color: 'success' };
  }
  return level > 30
    ? { icon: BatteryMediumIcon, color: 'warning' }
    : { icon: BatteryLowIcon, color: 'error' };
};

/** Alarm, ignition and battery of the latest position. Only what the device reports is shown. */
function StateIcons({ attributes }: Pick<Position, 'attributes'>) {
  const t = useTranslation();
  const { alarm, ignition, batteryLevel, charge } = attributes;
  const battery = batteryLook(Number(batteryLevel));

  return (
    <span className="flex shrink-0 items-center gap-1.5">
      {alarm !== undefined && (
        <StateIcon
          icon={TriangleAlertIcon}
          color="error"
          label={`${t('eventAlarm')}: ${formatAlarm(alarm, t)}`}
        />
      )}
      {ignition !== undefined && (
        <StateIcon
          icon={PowerIcon}
          color={ignition ? 'success' : 'neutral'}
          label={`${t('positionIgnition')}: ${formatBoolean(ignition, t)}`}
        />
      )}
      {batteryLevel !== undefined && (
        <StateIcon
          icon={charge ? BatteryChargingIcon : battery.icon}
          color={battery.color}
          label={`${t('positionBatteryLevel')}: ${formatPercentage(Number(batteryLevel))}`}
        />
      )}
    </span>
  );
}

/** What the settings `devicePrimary` and `deviceSecondary` name. Null when there is nothing. */
const fieldValue = (field: string, device: Device, position: Position | undefined): ReactNode => {
  switch (field) {
    case 'geofenceIds':
      return position?.geofenceIds?.length ? (
        <GeofencesValue geofenceIds={position.geofenceIds} />
      ) : null;
    case 'driverUniqueId': {
      const driver = position?.attributes.driverUniqueId;
      return driver ? <DriverValue driverUniqueId={String(driver)} /> : null;
    }
    case 'motion':
      return <MotionBar deviceId={device.id} />;
    default: {
      const value: unknown = device[field as keyof Device];
      return value === null || value === undefined || value === '' ? null : String(value);
    }
  }
};

interface Props {
  device: Device;
  /** Changes every minute, so that "5 minutes ago" stays true. */
  minute: number;
}

/** A device in the list. A click selects it. */
export const DeviceRow = memo(function DeviceRow({ device }: Props) {
  const t = useTranslation();
  const admin = useAdministrator();
  const selected = useDevicesStore((state) => state.selectedId === device.id);
  const position = useSessionStore((state) => state.positions[device.id]);
  const primaryField = useAttributePreference('devicePrimary', 'name');
  const secondaryField = useAttributePreference('deviceSecondary', '');

  const secondary = secondaryField && fieldValue(secondaryField, device, position);
  const status =
    device.status === 'online' || !device.lastUpdate
      ? formatStatus(device.status, t)
      : dayjs(device.lastUpdate).fromNow();

  return (
    <button
      type="button"
      aria-current={selected || undefined}
      disabled={!admin && device.disabled}
      onClick={() => devicesActions.selectId(device.id)}
      className={cn(
        'flex w-full items-center gap-3 px-3 text-start outline-none hover:bg-accent focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:ring-inset disabled:opacity-50',
        selected && 'bg-sidebar-accent hover:bg-sidebar-accent',
      )}
      style={{ height: deviceRowHeight }}
    >
      <DeviceImage device={device} />
      <span className="min-w-0 flex-1">
        <span className="block truncate font-medium">
          {fieldValue(primaryField, device, position) ?? device.name}
        </span>
        <span className="block truncate text-xs text-muted-foreground">
          {secondary && (
            <>
              {secondary}
              {' • '}
            </>
          )}
          <span className={textColors[getStatusColor(device.status)]}>{status}</span>
        </span>
      </span>
      {position && <StateIcons attributes={position.attributes} />}
    </button>
  );
});
