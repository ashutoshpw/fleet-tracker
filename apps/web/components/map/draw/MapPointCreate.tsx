// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useEffectEvent, useState } from 'react';
import { createPortal } from 'react-dom';
import type { MapMouseEvent } from 'maplibre-gl';
import { MapPinPlusIcon } from 'lucide-react';
import { api } from '@/lib/api';
import { useCatch } from '@/lib/hooks';
import { useLocalization } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import { controlPosition, getMap } from '../core/map';
import { fromMapCoordinates } from '../core/map-util';
import { useMapControl } from '../control/useMapControl';

/** The map button that adds a point of interest where the user clicks next. */
export function MapPointCreate() {
  const { t, direction } = useLocalization();
  const navigate = useNavigate();
  const container = useMapControl(controlPosition('top', 'start', direction));
  const [active, setActive] = useState(false);

  const createPoint = useCatch(async (longitude: number, latitude: number) => {
    const { id } = await api.create('points', { name: t('sharedPoint'), latitude, longitude });
    navigate(`/settings/point/${id}`);
  });
  const onMapClick = useEffectEvent(({ lngLat }: MapMouseEvent) => {
    setActive(false);
    createPoint(...fromMapCoordinates(lngLat.lng, lngLat.lat));
  });

  useEffect(() => {
    if (!active) {
      return undefined;
    }
    const map = getMap();
    const canvas = map.getCanvas();
    const onClick = (event: MapMouseEvent) => onMapClick(event);
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        setActive(false);
      }
    };
    canvas.style.cursor = 'crosshair';
    map.on('click', onClick);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      canvas.style.cursor = '';
      map.off('click', onClick);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [active]);

  const label = `${t('sharedAdd')}: ${t('sharedPoint')}`;
  return createPortal(
    <button
      type="button"
      aria-label={label}
      aria-pressed={active}
      title={label}
      className="fleet-map-button"
      onClick={() => setActive(!active)}
    >
      <MapPinPlusIcon className="size-4.5" />
    </button>,
    container,
  );
}
