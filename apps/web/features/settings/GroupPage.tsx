// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { TextField } from '@/components/common/fields';
import { SelectField } from '@/components/common/SelectField';
import { EditAttributesAccordion } from '@/components/settings/EditAttributesAccordion';
import { EditItemView, type Draft } from '@/components/settings/EditItemView';
import { FormSection } from '@/components/settings/FormSection';
import { api } from '@/lib/api';
import { useCommonDeviceAttributes } from '@/lib/attributes/useCommonDeviceAttributes';
import { useGroupAttributes } from '@/lib/attributes/useGroupAttributes';
import { useTranslation } from '@/lib/i18n/provider';
import type { Group } from '@/lib/types';
import { groupsActions } from '@/store';

export default function GroupPage() {
  const t = useTranslation();
  const commonDeviceAttributes = useCommonDeviceAttributes(t);
  const groupAttributes = useGroupAttributes(t);
  const [item, setItem] = useState<Draft<Group>>();

  return (
    <EditItemView
      endpoint="groups"
      item={item}
      setItem={setItem}
      valid={Boolean(item?.name)}
      onItemSaved={async () => groupsActions.refresh(await api.list('groups'))}
      breadcrumbs={['settingsTitle', 'groupDialog']}
    >
      <FormSection title={t('sharedRequired')} defaultOpen>
        <TextField
          label={t('sharedName')}
          value={item?.name}
          onChange={(name) => setItem({ ...item, name })}
        />
      </FormSection>
      <FormSection title={t('sharedExtra')}>
        <SelectField<Group>
          label={t('groupParent')}
          endpoint="groups"
          value={item?.groupId}
          onChange={(groupId) => setItem({ ...item, groupId: groupId ?? 0 })}
        />
      </FormSection>
      <EditAttributesAccordion
        attributes={item?.attributes}
        setAttributes={(attributes) => setItem({ ...item, attributes })}
        definitions={{ ...commonDeviceAttributes, ...groupAttributes }}
      />
    </EditItemView>
  );
}
