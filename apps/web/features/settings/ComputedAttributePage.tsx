// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useId, useState } from 'react';
import { Combobox } from '@/components/common/Combobox';
import {
  Field,
  NumberField,
  OptionField,
  TextAreaField,
  TextField,
} from '@/components/common/fields';
import { SelectField } from '@/components/common/SelectField';
import { EditItemView, type Draft } from '@/components/settings/EditItemView';
import { FormSection } from '@/components/settings/FormSection';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { usePositionAttributes } from '@/lib/attributes/usePositionAttributes';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import type { ComputedAttribute, Device } from '@/lib/types';
import { longMessageMs, messagesActions } from '@/store';

/** Fields of a position that can be computed. The others cannot be written. */
const allowedProperties = [
  'valid',
  'latitude',
  'longitude',
  'altitude',
  'speed',
  'course',
  'address',
  'accuracy',
];

/** Unlike most objects these have no attributes of their own, and the server refuses them. */
const defaultItem: Draft<ComputedAttribute> = {};

export default function ComputedAttributePage() {
  const t = useTranslation();
  const attributeId = useId();
  const positionAttributes = usePositionAttributes(t);
  const [item, setItem] = useState<Draft<ComputedAttribute>>();
  const [deviceId, setDeviceId] = useState<number | null>(null);

  const options = Object.entries(positionAttributes)
    .filter(([key, definition]) => !definition.property || allowedProperties.includes(key))
    .map(([key, { name }]) => ({ key, title: name }));
  const { attribute } = item ?? {};
  if (attribute && !options.some(({ key }) => key === attribute)) {
    options.unshift({ key: attribute, title: attribute });
  }

  const testExpression = useCatch(async () => {
    const result = await api.text('attributes/computed/test', {
      method: 'POST',
      query: { deviceId },
      json: item,
    });
    messagesActions.push({
      message: result || t('sharedNoData'),
      severity: 'info',
      duration: longMessageMs,
    });
  });

  return (
    <EditItemView
      endpoint="attributes/computed"
      item={item}
      setItem={setItem}
      defaultItem={defaultItem}
      valid={Boolean(item?.description && item.expression)}
      breadcrumbs={['settingsTitle', 'sharedComputedAttribute']}
    >
      <FormSection title={t('sharedRequired')} defaultOpen>
        <TextField
          label={t('sharedDescription')}
          value={item?.description}
          onChange={(description) => setItem({ ...item, description })}
        />
        <Field label={t('sharedAttribute')} id={attributeId}>
          <Combobox
            id={attributeId}
            options={options}
            selected={attribute ? [attribute] : []}
            onToggle={(key) =>
              setItem({
                ...item,
                attribute: key,
                type: positionAttributes[key]?.type ?? item?.type,
              })
            }
            onCreate={(key) => setItem({ ...item, attribute: key, type: item?.type ?? 'string' })}
            onClear={() => setItem({ ...item, attribute: undefined })}
          />
        </Field>
        <TextAreaField
          label={t('sharedExpression')}
          className="[&_textarea]:font-mono"
          rows={4}
          spellCheck={false}
          autoCapitalize="none"
          value={item?.expression}
          onChange={(expression) => setItem({ ...item, expression })}
        />
        <OptionField
          label={t('sharedType')}
          value={item?.type}
          onChange={(type) => setItem({ ...item, type })}
          disabled={Boolean(attribute && attribute in positionAttributes)}
          options={[
            { value: 'string', label: t('sharedTypeString') },
            { value: 'number', label: t('sharedTypeNumber') },
            { value: 'boolean', label: t('sharedTypeBoolean') },
          ]}
        />
      </FormSection>
      <FormSection title={t('sharedExtra')}>
        <NumberField
          label={t('sharedPriority')}
          step={1}
          value={item?.priority ?? 0}
          onChange={(priority) => setItem({ ...item, priority })}
        />
      </FormSection>
      <FormSection title={t('sharedTest')}>
        <SelectField<Device>
          label={t('sharedDevice')}
          endpoint="devices"
          value={deviceId}
          onChange={setDeviceId}
        />
        <Button
          variant="outline"
          disabled={!deviceId || !item?.expression}
          onClick={testExpression}
        >
          {t('sharedTestExpression')}
        </Button>
      </FormSection>
    </EditItemView>
  );
}
