// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { CheckboxField, TextField } from '@/components/common/fields';
import { SelectField } from '@/components/common/SelectField';
import { EditAttributesAccordion } from '@/components/settings/EditAttributesAccordion';
import { EditItemView, type Draft } from '@/components/settings/EditItemView';
import { FormSection } from '@/components/settings/FormSection';
import { useGeofenceAttributes } from '@/lib/attributes/useGeofenceAttributes';
import { useTranslation } from '@/lib/i18n/provider';
import type { Calendar, Geofence } from '@/lib/types';
import { geofencesActions } from '@/store';

/** Everything about a geofence but its shape, which is drawn on the map. */
export default function GeofencePage() {
  const t = useTranslation();
  const geofenceAttributes = useGeofenceAttributes(t);
  const [item, setItem] = useState<Draft<Geofence>>();

  return (
    <EditItemView
      endpoint="geofences"
      item={item}
      setItem={setItem}
      valid={Boolean(item?.name)}
      onItemSaved={(saved) => geofencesActions.update([saved])}
      breadcrumbs={['settingsTitle', 'sharedGeofence']}
    >
      <FormSection title={t('sharedRequired')} defaultOpen>
        <TextField
          label={t('sharedName')}
          value={item?.name}
          onChange={(name) => setItem({ ...item, name })}
        />
      </FormSection>
      <FormSection title={t('sharedExtra')}>
        <TextField
          label={t('sharedDescription')}
          value={item?.description}
          onChange={(description) => setItem({ ...item, description })}
        />
        <SelectField<Calendar>
          label={t('sharedCalendar')}
          endpoint="calendars"
          value={item?.calendarId}
          onChange={(calendarId) => setItem({ ...item, calendarId: calendarId ?? 0 })}
        />
        <CheckboxField
          label={t('sharedFilterMap')}
          checked={item?.attributes?.hide === true}
          onChange={(hide) => setItem({ ...item, attributes: { ...item?.attributes, hide } })}
        />
      </FormSection>
      <EditAttributesAccordion
        attributes={item?.attributes}
        setAttributes={(attributes) => setItem({ ...item, attributes })}
        definitions={geofenceAttributes}
      />
    </EditItemView>
  );
}
