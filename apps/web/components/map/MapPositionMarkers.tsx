// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useEffectEvent, useMemo } from 'react';
import type { MapMouseEvent } from 'maplibre-gl';
import { useAttributePreference } from '@/lib/preferences';
import type { Device, Position } from '@/lib/types';
import { formatTime, getStatusColor } from '@/lib/util/formatter';
import { useDevicesStore } from '@/store';
import { getMap } from './core/map';
import { mapIconKey } from './core/map-images';
import { fromMapCoordinates } from './core/map-util';
import { useDeviceIcons } from './core/useDeviceIcons';
import { MapMarkers, type MapMarker } from './MapMarkers';

interface Props {
  positions: readonly Position[];
  /** A click next to the markers. */
  onMapClick?: (latitude: number, longitude: number) => void;
  onMarkerClick?: (positionId: number, deviceId: number) => void;
  /** Colours the markers by the state of the device. */
  showStatus?: boolean;
  selectedPosition?: Position | null;
  titleField?: 'name' | 'fixTime';
  disabled?: boolean;
}

const markerImage = (device: Device, position: Position, showStatus: boolean | undefined) => {
  const color = showStatus ? position.attributes.color || getStatusColor(device.status) : 'neutral';
  return `${mapIconKey(device.category)}-${color}`;
};

/** A marker for each position. The selected device is on top and never part of a cluster. */
export function MapPositionMarkers({
  positions,
  onMapClick,
  onMarkerClick,
  showStatus,
  selectedPosition,
  titleField = 'name',
  disabled,
}: Props) {
  const devices = useDevicesStore((state) => state.items);
  const selectedDeviceId = useDevicesStore((state) => state.selectedId);
  const deviceIcons = useDeviceIcons();
  const cluster = useAttributePreference('mapCluster', true);
  const directionType = useAttributePreference('mapDirection', 'selected');
  const selectedPositionId = selectedPosition?.id;

  const handleMapClick = useEffectEvent((event: MapMouseEvent) => {
    // A marker that was clicked has already taken the event.
    if (!event.defaultPrevented) {
      const [longitude, latitude] = fromMapCoordinates(event.lngLat.lng, event.lngLat.lat);
      onMapClick?.(latitude, longitude);
    }
  });

  useEffect(() => {
    const map = getMap();
    const listener = (event: MapMouseEvent) => handleMapClick(event);
    map.on('click', listener);
    return () => {
      map.off('click', listener);
    };
  }, []);

  const [others, selected] = useMemo(() => {
    const markers = positions.flatMap((position): MapMarker[] => {
      const device = devices[position.deviceId];
      if (!device) {
        return [];
      }
      const directionShown =
        directionType === 'all' || (directionType !== 'none' && selectedPositionId === position.id);
      return [
        {
          id: position.id,
          deviceId: position.deviceId,
          latitude: position.latitude,
          longitude: position.longitude,
          image: deviceIcons[device.id] ?? markerImage(device, position, showStatus),
          title: titleField === 'fixTime' ? formatTime(position.fixTime, 'seconds') : device.name,
          rotation: position.course,
          direction: directionShown && position.course > 0,
        },
      ];
    });
    return [
      markers.filter((marker) => marker.deviceId !== selectedDeviceId),
      markers.filter((marker) => marker.deviceId === selectedDeviceId),
    ];
  }, [
    positions,
    devices,
    deviceIcons,
    directionType,
    selectedPositionId,
    selectedDeviceId,
    showStatus,
    titleField,
  ]);

  const common = {
    showTitles: true,
    direction: true,
    disabled,
    onClick: onMarkerClick
      ? ({ id, deviceId }: { id: number; deviceId: number }) => onMarkerClick(id, deviceId)
      : undefined,
  };
  return (
    <>
      <MapMarkers markers={others} cluster={cluster} {...common} />
      <MapMarkers markers={selected} {...common} />
    </>
  );
}
