// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { useParams } from 'next/navigation';
import { NumberField } from '@/components/common/fields';
import { FormPage } from '@/components/settings/FormPage';
import { FormSection } from '@/components/settings/FormSection';
import { api } from '@/lib/api';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import { useAttributePreference } from '@/lib/preferences';
import type { DeviceAccumulators } from '@/lib/types';
import { distanceFromMeters, distanceToMeters, distanceUnitString } from '@/lib/util/converter';
import { useSessionStore } from '@/store';

const hourMs = 3_600_000;

/** Corrects the total distance and the engine hours that are counted for a device. */
export default function AccumulatorsPage() {
  const t = useTranslation();
  const navigate = useNavigate();
  const { deviceId } = useParams<{ deviceId: string }>();
  const distanceUnit = useAttributePreference('distanceUnit');
  const position = useSessionStore((state) => state.positions[deviceId]);
  const [changes, setChanges] = useState<Partial<DeviceAccumulators>>({});
  // The first position counts. Later ones must not change the fields while somebody types.
  const [initial, setInitial] = useState(position);
  if (!initial && position) {
    setInitial(position);
  }

  const item = {
    deviceId: Number(deviceId),
    hours: Number(initial?.attributes.hours ?? 0),
    totalDistance: Number(initial?.attributes.totalDistance ?? 0),
    ...changes,
  };

  const handleSave = useCatch(async () => {
    await api.send(`devices/${deviceId}/accumulators`, { method: 'PUT', json: item });
    navigate(-1);
  });

  return (
    <FormPage
      breadcrumbs={['sharedDeviceAccumulators']}
      onSubmit={handleSave}
      valid={Boolean(initial)}
    >
      <FormSection title={t('sharedRequired')} defaultOpen>
        {initial ? (
          <>
            <NumberField
              label={t('positionHours')}
              value={item.hours / hourMs}
              onChange={(hours) => setChanges({ ...changes, hours: hours * hourMs })}
            />
            <NumberField
              label={`${t('deviceTotalDistance')} (${distanceUnitString(distanceUnit, t)})`}
              value={distanceFromMeters(item.totalDistance, distanceUnit)}
              onChange={(distance) =>
                setChanges({ ...changes, totalDistance: distanceToMeters(distance, distanceUnit) })
              }
            />
          </>
        ) : (
          <p className="text-muted-foreground">{t('sharedNoData')}</p>
        )}
      </FormSection>
    </FormPage>
  );
}
