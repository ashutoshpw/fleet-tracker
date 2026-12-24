// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { PlusIcon, XIcon } from 'lucide-react';
import { CheckboxField, NumberField, TextField } from '@/components/common/fields';
import { IconButton } from '@/components/common/IconButton';
import { Button } from '@/components/ui/button';
import type { AttributeDefinitions, AttributeType } from '@/lib/attributes/types';
import { useTranslation } from '@/lib/i18n/provider';
import { useFeatures } from '@/lib/permissions';
import { useAttributeUnits } from '@/lib/preferences';
import type { Attributes, AttributeValue } from '@/lib/types';
import { attributeFromRaw, attributeToRaw, attributeUnitString } from '@/lib/util/attribute-units';
import { AddAttributeDialog, type NewAttribute } from './AddAttributeDialog';
import { FormSection } from './FormSection';

/** These have fields of their own on the user, server and preferences pages. */
const hiddenKeys = ['speedUnit', 'distanceUnit', 'altitudeUnit', 'volumeUnit', 'timezone'];

const emptyValues: Record<AttributeType, AttributeValue> = {
  string: '',
  number: 0,
  boolean: false,
};

const typeOf = (value: AttributeValue): AttributeType =>
  typeof value === 'number' || typeof value === 'boolean'
    ? (typeof value as 'number' | 'boolean')
    : 'string';

interface Props {
  attributes: Attributes | undefined;
  setAttributes: (attributes: Attributes) => void;
  /** The known attributes of this kind of item, from the hooks in lib/attributes. */
  definitions: AttributeDefinitions;
  /** Opens the section and puts the cursor in the field of this attribute. */
  focusAttribute?: string;
}

/** Edits free attributes. Values with a unit are shown and entered in the user's own unit. */
export function EditAttributesAccordion({
  attributes = {},
  setAttributes,
  definitions,
  focusAttribute,
}: Props) {
  const t = useTranslation();
  const units = useAttributeUnits();
  const { disableAttributes } = useFeatures();
  const [adding, setAdding] = useState(false);

  if (disableAttributes) {
    return null;
  }

  const update = (key: string, value: AttributeValue) =>
    setAttributes({ ...attributes, [key]: value });

  const remove = (key: string) => {
    const { [key]: _removed, ...others } = attributes;
    setAttributes(others);
  };

  const handleAdd = (attribute: NewAttribute | null) => {
    setAdding(false);
    if (attribute) {
      update(attribute.key, emptyValues[attribute.type]);
    }
  };

  const entries = Object.entries(attributes)
    .filter(([key]) => !hiddenKeys.includes(key))
    .map(([key, value]) => {
      const dataType = definitions[key]?.dataType;
      const unit = attributeUnitString(dataType, units, t);
      const name = definitions[key]?.name ?? key;
      return {
        key,
        value,
        type: typeOf(value),
        dataType,
        label: unit ? `${name} (${unit})` : name,
      };
    });

  return (
    <FormSection title={t('sharedAttributes')} defaultOpen={Boolean(focusAttribute)}>
      {entries
        .filter(({ type }) => type !== 'boolean')
        .map(({ key, value, type, dataType, label }) => {
          const common = {
            label,
            autoFocus: focusAttribute === key,
            endAdornment: (
              <IconButton label={t('sharedRemove')} size="icon-xs" onClick={() => remove(key)}>
                <XIcon />
              </IconButton>
            ),
          };
          return type === 'number' ? (
            <NumberField
              key={key}
              {...common}
              value={attributeFromRaw(value, dataType, units) as number}
              onChange={(number) => update(key, attributeToRaw(number, dataType, units))}
            />
          ) : (
            <TextField
              key={key}
              {...common}
              value={value as string | null}
              onChange={(text) => update(key, text)}
            />
          );
        })}
      {entries
        .filter(({ type }) => type === 'boolean')
        .map(({ key, value, label }) => (
          <div key={key} className="flex items-center gap-2">
            <CheckboxField
              className="flex-1"
              label={label}
              checked={value === true}
              onChange={(checked) => update(key, checked)}
            />
            <IconButton label={t('sharedRemove')} size="icon-xs" onClick={() => remove(key)}>
              <XIcon />
            </IconButton>
          </div>
        ))}
      <Button variant="outline" onClick={() => setAdding(true)}>
        <PlusIcon />
        {t('sharedAdd')}
      </Button>
      {adding && <AddAttributeDialog definitions={definitions} onResult={handleAdd} />}
    </FormSection>
  );
}
