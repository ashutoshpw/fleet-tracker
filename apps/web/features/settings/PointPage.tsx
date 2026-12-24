// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { TextField } from '@/components/common/fields';
import { EditAttributesAccordion } from '@/components/settings/EditAttributesAccordion';
import { EditItemView, type Draft } from '@/components/settings/EditItemView';
import { FormSection } from '@/components/settings/FormSection';
import { useTranslation } from '@/lib/i18n/provider';
import type { Point } from '@/lib/types';

/** Names and describes a point of interest. Its place is chosen on the map. */
export default function PointPage() {
  const t = useTranslation();
  const [item, setItem] = useState<Draft<Point>>();

  return (
    <EditItemView
      endpoint="points"
      item={item}
      setItem={setItem}
      valid={Boolean(item?.name)}
      breadcrumbs={['settingsTitle', 'sharedPoint']}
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
      </FormSection>
      <EditAttributesAccordion
        attributes={item?.attributes}
        setAttributes={(attributes) => setItem({ ...item, attributes })}
        definitions={{}}
      />
    </EditItemView>
  );
}
