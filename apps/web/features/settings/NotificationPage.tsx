// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { CheckboxField, TextField } from '@/components/common/fields';
import { SelectField } from '@/components/common/SelectField';
import { useAlarmOptions, type AlarmOption } from '@/components/settings/useAlarmOptions';
import { EditItemView, type Draft } from '@/components/settings/EditItemView';
import { FormSection } from '@/components/settings/FormSection';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import type { AttributeValue, Calendar, Command, Geofence, Notification } from '@/lib/types';
import { prefixString, splitList } from '@/lib/util/string-utils';

interface Typed {
  type: string;
}
const typeOf = (it: Typed) => it.type;

const geofenceTypes = ['geofenceEnter', 'geofenceExit', 'geofenceCrossed'];

export default function NotificationPage() {
  const t = useTranslation();
  const alarms = useAlarmOptions();
  const [item, setItem] = useState<Draft<Notification>>();
  const [testing, setTesting] = useState(false);

  const notificators = splitList(item?.notificators);
  const sendsCommand = notificators.includes('command');
  const aboutGeofences = geofenceTypes.includes(item?.type ?? '');

  // An undefined value is left out of the request, which removes the attribute.
  const setAttribute = (key: string, value: AttributeValue) =>
    setItem({ ...item, attributes: { ...item?.attributes, [key]: value } });

  const testNotificators = useCatch(async () => {
    setTesting(true);
    try {
      await Promise.all(
        notificators.map((notificator) =>
          api.send(`notifications/test/${notificator}`, { method: 'POST', json: item }),
        ),
      );
    } finally {
      setTesting(false);
    }
  });

  return (
    <EditItemView
      endpoint="notifications"
      item={item}
      setItem={setItem}
      valid={Boolean(item?.type && notificators.length && (!sendsCommand || item.commandId))}
      breadcrumbs={['settingsTitle', 'sharedNotification']}
    >
      <FormSection title={t('sharedRequired')} defaultOpen>
        <SelectField<Typed, string>
          label={t('sharedType')}
          endpoint="notifications/types"
          keyGetter={typeOf}
          titleGetter={(it) => t(prefixString('event', it.type))}
          value={item?.type}
          onChange={(type) => setItem({ ...item, type: type ?? undefined })}
          helperText={aboutGeofences ? t('notificationGeofenceLabel') : undefined}
        />
        {item?.type === 'alarm' && (
          <SelectField<AlarmOption, string>
            multiple
            label={t('sharedAlarms')}
            data={alarms}
            keyGetter={(it) => it.key}
            value={splitList(item.attributes?.alarms)}
            onChange={(keys) => setAttribute('alarms', keys.join(','))}
          />
        )}
        <SelectField<Typed, string>
          multiple
          label={t('notificationNotificators')}
          endpoint="notifications/notificators"
          keyGetter={typeOf}
          titleGetter={(it) => t(prefixString('notificator', it.type))}
          value={notificators}
          onChange={(keys) => setItem({ ...item, notificators: keys.join(',') })}
        />
        {sendsCommand && (
          <SelectField<Command>
            label={t('sharedSavedCommand')}
            endpoint="commands"
            titleGetter={(it) => it.description ?? t(prefixString('command', it.type))}
            value={item?.commandId}
            onChange={(commandId) => setItem({ ...item, commandId: commandId ?? 0 })}
          />
        )}
        <Button
          variant="outline"
          disabled={!notificators.length || testing}
          onClick={testNotificators}
        >
          {t('sharedTestNotificators')}
        </Button>
        <CheckboxField
          label={t('notificationAlways')}
          checked={item?.always}
          onChange={(always) => setItem({ ...item, always })}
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
        {aboutGeofences && (
          <SelectField<Geofence, string>
            multiple
            label={t('sharedGeofences')}
            endpoint="geofences"
            keyGetter={(it) => String(it.id)}
            value={splitList(item?.attributes?.geofenceIds)}
            onChange={(ids) => setAttribute('geofenceIds', ids.join(',') || undefined)}
          />
        )}
        <CheckboxField
          label={t('sharedPriority')}
          checked={item?.attributes?.priority === true}
          onChange={(priority) => setAttribute('priority', priority)}
        />
      </FormSection>
    </EditItemView>
  );
}
