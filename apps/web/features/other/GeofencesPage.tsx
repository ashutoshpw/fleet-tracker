// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useRef, useState } from 'react';
import { UploadIcon } from 'lucide-react';
import { IconButton } from '@/components/common/IconButton';
import { MapListLayout } from '@/components/common/MapListLayout';
import { MapGeofenceEdit } from '@/components/map/draw/MapGeofenceEdit';
import { MapGeofenceFocus } from '@/components/map/draw/MapGeofenceFocus';
import { MapGeofence } from '@/components/map/MapGeofence';
import { api } from '@/lib/api';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import { useRestriction } from '@/lib/permissions';
import type { Geofence } from '@/lib/types';
import { geofencesActions, useGeofencesStore } from '@/store';
import { ItemList } from './ItemList';

/** The first track of a GPX file as an area. Null when there is no line in it. */
export const gpxToArea = (text: string): string | null => {
  const xml = new DOMParser().parseFromString(text, 'text/xml');
  const points = [...(xml.querySelector('trkseg')?.querySelectorAll('trkpt') ?? [])];
  const places = points.map((point) => `${point.getAttribute('lat')} ${point.getAttribute('lon')}`);
  return places.length > 1 ? `LINESTRING (${places.join(', ')})` : null;
};

function UploadButton() {
  const t = useTranslation();
  const navigate = useNavigate();
  const input = useRef<HTMLInputElement>(null);

  const upload = useCatch(async (file: File) => {
    const area = gpxToArea(await file.text());
    if (!area) {
      throw new Error(`${file.name}: ${t('sharedNoData')}`);
    }
    const { id } = await api.create('geofences', { name: t('sharedGeofence'), area });
    navigate(`/settings/geofence/${id}`);
  });

  return (
    <>
      <input
        ref={input}
        type="file"
        accept=".gpx"
        aria-label={t('sharedUpload')}
        className="hidden"
        onChange={(event) => {
          const file = event.target.files?.[0];
          if (file) {
            upload(file);
          }
          // Lets the same file be chosen again.
          event.target.value = '';
        }}
      />
      <IconButton label={`${t('sharedUpload')} (GPX)`} onClick={() => input.current?.click()}>
        <UploadIcon />
      </IconButton>
    </>
  );
}

export default function GeofencesPage() {
  const t = useTranslation();
  const readonly = useRestriction('readonly');
  const geofences = useGeofencesStore((state) => state.items);
  // A new object for each click, so that a second one moves the map again.
  const [target, setTarget] = useState<{ geofence: Geofence }>();

  const refresh = useCatch(async () => geofencesActions.refresh(await api.list('geofences')));

  return (
    <MapListLayout
      title={t('sharedGeofences')}
      actions={!readonly && <UploadButton />}
      list={
        <ItemList
          items={Object.values(geofences)}
          selectedId={target?.geofence.id}
          onSelect={(id) => {
            const geofence = geofences[id];
            setTarget(geofence && { geofence });
          }}
          editPath="/settings/geofence"
          endpoint="geofences"
          onReload={refresh}
          readonly={readonly}
        />
      }
    >
      {readonly ? <MapGeofence /> : <MapGeofenceEdit showHint={!target} />}
      {target && <MapGeofenceFocus target={target} />}
    </MapListLayout>
  );
}
