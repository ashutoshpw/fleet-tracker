// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { useSearchParams } from 'next/navigation';
import { CheckboxField, TextField } from '@/components/common/fields';
import { FileInput } from '@/components/common/FileInput';
import { ServerQrCodeDialog } from '@/components/common/QrCodeDialog';
import { SelectField } from '@/components/common/SelectField';
import { EditAttributesAccordion } from '@/components/settings/EditAttributesAccordion';
import { EditItemView, type Draft } from '@/components/settings/EditItemView';
import { ExpirationField } from '@/components/settings/ExpirationField';
import { FormSection } from '@/components/settings/FormSection';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { useCommonDeviceAttributes } from '@/lib/attributes/useCommonDeviceAttributes';
import { useDeviceAttributes } from '@/lib/attributes/useDeviceAttributes';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useManager } from '@/lib/permissions';
import type { Calendar, Device, Group } from '@/lib/types';
import { deviceCategories } from '@/lib/util/device-categories';
import { prefixString } from '@/lib/util/string-utils';
import { devicesActions, useDevicesStore } from '@/store';

/** The attribute that holds the name of an uploaded picture. */
const pictures = { icon: 'deviceIcon', image: 'deviceImage' } as const;

/** Shows the change at once. What the live socket knows better than this form is kept. */
const updateStore = (saved: Device) => {
  const live = useDevicesStore.getState().items[saved.id];
  const { status, lastUpdate, positionId } = live ?? saved;
  devicesActions.update([{ ...saved, status, lastUpdate, positionId }]);
};

export default function DevicePage() {
  const t = useTranslation();
  const manager = useManager();
  const commonDeviceAttributes = useCommonDeviceAttributes(t);
  const deviceAttributes = useDeviceAttributes(t);

  // Phone apps open this page with their own identifier.
  const uniqueId = useSearchParams().get('uniqueId');
  const [item, setItem] = useState<Draft<Device> | undefined>(
    uniqueId ? { uniqueId, attributes: {} } : undefined,
  );
  const [showQr, setShowQr] = useState(false);
  const [uploading, setUploading] = useState(false);

  const handlePicture = useCatch(async (type: keyof typeof pictures, file: File | null) => {
    let name: string | undefined;
    if (file) {
      setUploading(true);
      try {
        name = await api.text(`devices/${item?.id}/${type}`, { method: 'POST', body: file });
      } finally {
        setUploading(false);
      }
    }
    // An undefined value is left out of the request, which removes the attribute.
    setItem((previous) => ({
      ...previous,
      attributes: { ...previous?.attributes, [pictures[type]]: name },
    }));
  });

  const categories = deviceCategories
    .map((id) => ({ id, name: t(prefixString('category', id)) }))
    .sort((a, b) => a.name.localeCompare(b.name));

  return (
    <EditItemView
      endpoint="devices"
      item={item}
      setItem={setItem}
      valid={Boolean(item?.name && item.uniqueId) && !uploading}
      onItemSaved={updateStore}
      breadcrumbs={['settingsTitle', 'sharedDevice']}
    >
      <FormSection title={t('sharedRequired')} defaultOpen>
        <TextField
          label={t('sharedName')}
          value={item?.name}
          onChange={(name) => setItem({ ...item, name })}
        />
        <TextField
          label={t('deviceIdentifier')}
          helperText={t('deviceIdentifierHelp')}
          value={item?.uniqueId}
          onChange={(value) => setItem({ ...item, uniqueId: value })}
          disabled={Boolean(uniqueId)}
        />
      </FormSection>
      <FormSection title={t('sharedExtra')}>
        <SelectField<Group>
          label={t('groupParent')}
          endpoint="groups"
          value={item?.groupId}
          onChange={(groupId) => setItem({ ...item, groupId: groupId ?? 0 })}
        />
        <TextField
          type="tel"
          label={t('sharedPhone')}
          value={item?.phone}
          onChange={(phone) => setItem({ ...item, phone })}
        />
        <TextField
          label={t('deviceModel')}
          value={item?.model}
          onChange={(model) => setItem({ ...item, model })}
        />
        <TextField
          label={t('deviceContact')}
          value={item?.contact}
          onChange={(contact) => setItem({ ...item, contact })}
        />
        <SelectField<{ id: string; name: string }, string>
          label={t('deviceCategory')}
          data={categories}
          value={item?.category || 'default'}
          onChange={(category) => setItem({ ...item, category })}
          clearable={false}
        />
        <SelectField<Calendar>
          label={t('sharedCalendar')}
          endpoint="calendars"
          value={item?.calendarId}
          onChange={(calendarId) => setItem({ ...item, calendarId: calendarId ?? 0 })}
        />
        <ExpirationField
          value={item?.expirationTime}
          onChange={(expirationTime) => setItem({ ...item, expirationTime })}
          disabled={!manager}
        />
        <CheckboxField
          label={t('sharedDisabled')}
          checked={item?.disabled}
          onChange={(disabled) => setItem({ ...item, disabled })}
          disabled={!manager}
        />
        <Button variant="outline" onClick={() => setShowQr(true)}>
          {t('sharedQrCode')}
        </Button>
      </FormSection>
      {item?.id && (
        <FormSection title={t('attributeDeviceImage')}>
          <FileInput
            label={t('attributeDeviceIcon')}
            accept="image/png,image/jpeg,image/gif,image/webp"
            value={item.attributes?.deviceIcon as string | undefined}
            onChange={(file) => handlePicture('icon', file)}
            disabled={uploading}
          />
          <FileInput
            label={t('attributeDeviceImage')}
            accept="image/*"
            value={item.attributes?.deviceImage as string | undefined}
            onChange={(file) => handlePicture('image', file)}
            disabled={uploading}
          />
        </FormSection>
      )}
      <EditAttributesAccordion
        attributes={item?.attributes}
        setAttributes={(attributes) => setItem({ ...item, attributes })}
        definitions={{ ...commonDeviceAttributes, ...deviceAttributes }}
      />
      <ServerQrCodeDialog open={showQr} onClose={() => setShowQr(false)} />
    </EditItemView>
  );
}
