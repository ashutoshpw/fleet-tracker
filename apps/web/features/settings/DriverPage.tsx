// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { TextField } from '@/components/common/fields';
import { EditAttributesAccordion } from '@/components/settings/EditAttributesAccordion';
import { EditItemView, type Draft } from '@/components/settings/EditItemView';
import { FormSection } from '@/components/settings/FormSection';
import { api } from '@/lib/api';
import { useTranslation } from '@/lib/i18n/provider';
import type { Driver } from '@/lib/types';
import { driversActions } from '@/store';

export default function DriverPage() {
  const t = useTranslation();
  const [item, setItem] = useState<Draft<Driver>>();

  return (
    <EditItemView
      endpoint="drivers"
      item={item}
      setItem={setItem}
      valid={Boolean(item?.name && item.uniqueId)}
      onItemSaved={async () => driversActions.refresh(await api.list('drivers'))}
      breadcrumbs={['settingsTitle', 'sharedDriver']}
    >
      <FormSection title={t('sharedRequired')} defaultOpen>
        <TextField
          label={t('sharedName')}
          value={item?.name}
          onChange={(name) => setItem({ ...item, name })}
        />
        <TextField
          label={t('deviceIdentifier')}
          value={item?.uniqueId}
          onChange={(uniqueId) => setItem({ ...item, uniqueId })}
        />
      </FormSection>
      <EditAttributesAccordion
        attributes={item?.attributes}
        setAttributes={(attributes) => setItem({ ...item, attributes })}
        definitions={{}}
      />
    </EditItemView>
  );
}
