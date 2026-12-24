// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useId, useMemo, useState } from 'react';
import { Combobox } from '@/components/common/Combobox';
import { Field, OptionField } from '@/components/common/fields';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogFooter, DialogTitle } from '@/components/ui/dialog';
import type { AttributeDefinitions, AttributeType } from '@/lib/attributes/types';
import { useTranslation } from '@/lib/i18n/provider';

export interface NewAttribute {
  key: string;
  type: AttributeType;
}

interface Props {
  definitions: AttributeDefinitions;
  /** Gets null when the dialog is cancelled. */
  onResult: (attribute: NewAttribute | null) => void;
}

/** Asks for an attribute: one of the known ones, or any other name together with its type. */
export function AddAttributeDialog({ definitions, onResult }: Props) {
  const t = useTranslation();
  const id = useId();
  const [key, setKey] = useState('');
  const [customType, setCustomType] = useState<AttributeType>('string');

  const known = definitions[key];
  const type = known ? (known.type ?? 'string') : customType;

  const options = useMemo(() => {
    const items = Object.entries(definitions)
      .map(([name, definition]) => ({ key: name, title: definition.name || name }))
      .sort((a, b) => a.title.localeCompare(b.title));
    return key && !known ? [{ key, title: key }, ...items] : items;
  }, [definitions, key, known]);

  return (
    <Dialog open onOpenChange={(open) => !open && onResult(null)}>
      <DialogContent aria-describedby={undefined}>
        <DialogTitle>{t('sharedAttribute')}</DialogTitle>
        <Field label={t('sharedName')} id={id}>
          <Combobox
            id={id}
            options={options}
            selected={key ? [key] : []}
            onToggle={setKey}
            onCreate={setKey}
            onClear={() => setKey('')}
          />
        </Field>
        <OptionField
          label={t('sharedType')}
          value={type}
          onChange={setCustomType}
          disabled={Boolean(known)}
          options={[
            { value: 'string', label: t('sharedTypeString') },
            { value: 'number', label: t('sharedTypeNumber') },
            { value: 'boolean', label: t('sharedTypeBoolean') },
          ]}
        />
        <DialogFooter>
          <Button variant="outline" onClick={() => onResult(null)}>
            {t('sharedCancel')}
          </Button>
          <Button disabled={!key} onClick={() => onResult({ key, type })}>
            {t('sharedAdd')}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
