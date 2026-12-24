// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { TextField } from '@/components/common/fields';
import { BaseCommandView } from '@/components/settings/BaseCommandView';
import { EditItemView, type Draft } from '@/components/settings/EditItemView';
import { FormSection } from '@/components/settings/FormSection';
import { useTranslation } from '@/lib/i18n/provider';
import type { Command } from '@/lib/types';

export default function CommandPage() {
  const t = useTranslation();
  const [item, setItem] = useState<Draft<Command>>();

  return (
    <EditItemView
      endpoint="commands"
      item={item}
      setItem={setItem}
      valid={Boolean(item?.type)}
      breadcrumbs={['settingsTitle', 'sharedSavedCommand']}
    >
      <FormSection title={t('sharedRequired')} defaultOpen>
        <TextField
          label={t('sharedDescription')}
          value={item?.description}
          onChange={(description) => setItem({ ...item, description })}
        />
        {item && <BaseCommandView item={item} setItem={setItem} />}
      </FormSection>
    </EditItemView>
  );
}
