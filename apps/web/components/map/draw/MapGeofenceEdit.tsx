// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import './draw.css';
import { useCallback, useEffect, useEffectEvent, useState } from 'react';
import { createPortal } from 'react-dom';
import MapboxDraw, { type DrawEvents, type DrawMode } from '@mapbox/mapbox-gl-draw';
import type { Feature, Geometry } from 'geojson';
import type { Map as MapLibreMap } from 'maplibre-gl';
import { PentagonIcon, SplineIcon, Trash2Icon, type LucideIcon } from 'lucide-react';
import { RemoveDialog } from '@/components/common/RemoveDialog';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { api } from '@/lib/api';
import { useCatch, useCatchCallback } from '@/lib/hooks';
import { useLocalization } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import { geofencesActions, useGeofencesStore } from '@/store';
import { controlPosition, getMap } from '../core/map';
import { findFonts, geofenceToFeature, geometryToArea } from '../core/map-util';
import { useMapControl } from '../control/useMapControl';
import { createDrawStyles } from './draw-styles';

// With this name the library handles Enter and Escape while the map has the focus.
MapboxDraw.constants.classes.CANVAS = 'maplibregl-canvas';

/** Listens to an event of the drawing library, which the types of the map do not know. */
const listen = <K extends keyof DrawEvents>(
  map: MapLibreMap,
  type: K,
  listener: (event: DrawEvents[K]) => void,
) => {
  const target = map as unknown as Record<
    'on' | 'off',
    (type: string, listener: (event: DrawEvents[K]) => void) => void
  >;
  target.on(type, listener);
  return () => target.off(type, listener);
};

/** Whether a shape still is one. Removing its corners one by one leaves less than that. */
export const isComplete = (geometry: Geometry): boolean => {
  switch (geometry.type) {
    case 'Polygon':
      // The first corner is there twice, because a ring ends where it starts.
      return geometry.coordinates.every((ring) => ring.length >= 4);
    case 'LineString':
      return geometry.coordinates.length >= 2;
    default:
      return true;
  }
};

interface ShapeButtonProps {
  label: string;
  icon: LucideIcon;
  pressed?: boolean;
  onClick: () => void;
}

const ShapeButton = ({ label, icon: Icon, pressed, onClick, ...props }: ShapeButtonProps) => (
  <button
    type="button"
    aria-label={label}
    aria-pressed={pressed}
    title={label}
    className="fleet-map-button"
    onClick={onClick}
    {...props}
  >
    <Icon className="size-4.5" />
  </button>
);

/**
 * Draws new geofences and changes the existing ones: click one, then drag it, or click it again
 * and drag its corners. Each change is saved at once.
 */
export function MapGeofenceEdit({ showHint }: { showHint: boolean }) {
  const { t, direction } = useLocalization();
  const navigate = useNavigate();
  const geofences = useGeofencesStore((state) => state.items);
  const container = useMapControl(controlPosition('top', 'start', direction));

  const [draw] = useState(
    () =>
      new MapboxDraw({
        displayControlsDefault: false,
        boxSelect: false,
        userProperties: true,
        styles: createDrawStyles(findFonts(getMap())),
      }),
  );
  const [mode, setMode] = useState<DrawMode>('simple_select');
  const [used, setUsed] = useState(false);
  const [removingId, setRemovingId] = useState<number | null>(null);

  const refresh = useCatchCallback(
    async () => geofencesActions.refresh(await api.list('geofences')),
    [],
  );

  /** Shows what is stored, which also takes back a change that was not saved. */
  const showStored = useCallback(() => {
    const features = Object.values(geofences)
      .flatMap((geofence) => geofenceToFeature(geofence) ?? [])
      .filter((feature) => feature.geometry.type !== 'GeometryCollection');
    draw.set({ type: 'FeatureCollection', features });
  }, [draw, geofences]);

  const createGeofence = useCatch(async ({ geometry }: Feature) => {
    showStored();
    const area = geometryToArea(geometry);
    const { id } = await api.create('geofences', { name: t('sharedGeofence'), area });
    navigate(`/settings/geofence/${id}`);
  });

  const saveChanges = useCatch(async (features: Feature[]) => {
    try {
      for (const { id, geometry } of features) {
        const geofence = geofences[String(id)];
        if (geofence && isComplete(geometry)) {
          await api.update('geofences', { ...geofence, area: geometryToArea(geometry) });
        }
      }
    } finally {
      refresh();
    }
  });

  const onCreate = useEffectEvent((event: DrawEvents['draw.create']) => {
    if (event.features[0]) {
      createGeofence(event.features[0]);
    }
  });
  const onUpdate = useEffectEvent((event: DrawEvents['draw.update']) =>
    saveChanges(event.features),
  );

  useEffect(() => {
    refresh();
    const map = getMap();
    map.addControl(draw, 'top-left');
    const subscriptions = [
      listen(map, 'draw.create', (event) => onCreate(event)),
      listen(map, 'draw.update', (event) => onUpdate(event)),
      // The shape is gone from the map now. The geofence only goes once the user has agreed.
      listen(map, 'draw.delete', ({ features }) => setRemovingId(Number(features[0]?.id))),
      // Not all changes of the mode are reported, but each one is drawn.
      listen(map, 'draw.render', () => setMode(draw.getMode())),
      listen(map, 'draw.modechange', () => setUsed(true)),
      listen(map, 'draw.selectionchange', () => setUsed(true)),
    ];
    return () => {
      subscriptions.forEach((unsubscribe) => unsubscribe());
      map.removeControl(draw);
    };
  }, [draw, refresh]);

  // After the control was added, because it drops its shapes when it is removed.
  useEffect(() => showStored(), [showStored]);

  /** Starts to draw, or stops if that shape is being drawn. */
  const toggle = (next: 'draw_polygon' | 'draw_line_string') => {
    draw.changeMode(mode === next ? 'simple_select' : next);
    setUsed(true);
    getMap().getCanvas().focus();
  };

  const removing = removingId === null ? undefined : geofences[removingId];

  return (
    <>
      {createPortal(
        <>
          <Tooltip open={showHint && !used}>
            <TooltipTrigger asChild>
              <ShapeButton
                label={t('mapShapePolygon')}
                icon={PentagonIcon}
                pressed={mode === 'draw_polygon'}
                onClick={() => toggle('draw_polygon')}
              />
            </TooltipTrigger>
            <TooltipContent side={direction === 'rtl' ? 'left' : 'right'}>
              {t('sharedGeofenceHint')}
            </TooltipContent>
          </Tooltip>
          <ShapeButton
            label={t('mapShapePolyline')}
            icon={SplineIcon}
            pressed={mode === 'draw_line_string'}
            onClick={() => toggle('draw_line_string')}
          />
          <ShapeButton label={t('sharedRemove')} icon={Trash2Icon} onClick={() => draw.trash()} />
        </>,
        container,
      )}
      {removing && (
        <RemoveDialog
          open
          endpoint="geofences"
          itemId={removing.id}
          itemName={removing.name}
          onResult={(removed) => {
            setRemovingId(null);
            if (removed) {
              refresh();
            } else {
              showStored();
            }
          }}
        />
      )}
    </>
  );
}
