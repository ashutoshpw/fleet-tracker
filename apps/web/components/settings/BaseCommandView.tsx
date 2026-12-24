// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useId, useState } from 'react';
import { Combobox } from '@/components/common/Combobox';
import { CheckboxField, Field, NumberField, TextField } from '@/components/common/fields';
import { api } from '@/lib/api';
import type { AttributeType } from '@/lib/attributes/types';
import { useCommandAttributes } from '@/lib/attributes/useCommandAttributes';
import { useAsyncTask } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useRestriction } from '@/lib/permissions';
import type { Attributes, AttributeValue, Command, CommandType } from '@/lib/types';
import { prefixString } from '@/lib/util/string-utils';
import { useServer } from '@/store';
import type { Draft } from './EditItemView';

interface Props {
  item: Draft<Command>;
  setItem: (item: Draft<Command>) => void;
  /** Offers what this device understands, and the saved commands that can be sent to it. */
  deviceId?: string;
  /** The chosen saved command, or 0. */
  savedId?: number;
  setSavedId?: (id: number) => void;
}

const emptyValues: Record<AttributeType, AttributeValue> = {
  string: '',
  number: 0,
  boolean: false,
};

/** The type of a command and the fields that belong to the type. */
export function BaseCommandView({ item, setItem, deviceId, savedId = 0, setSavedId }: Props) {
  const t = useTranslation();
  const id = useId();
  const limitCommands = useRestriction('limitCommands');
  const { textEnabled } = useServer();
  const commandAttributes = useCommandAttributes(t);
  const [saved, setSaved] = useState<Command[]>();
  const [types, setTypes] = useState<CommandType[]>();

  useAsyncTask(
    async ({ signal }) => {
      const query = deviceId ? { deviceId } : undefined;
      const [savedCommands, commandTypes] = await Promise.all([
        deviceId ? api.json<Command[]>('commands/send', { query, signal }) : [],
        // Whoever is limited to saved commands gets no other choice.
        deviceId && limitCommands
          ? []
          : api.json<CommandType[]>('commands/types', { query, signal }),
      ]);
      setSaved(savedCommands);
      setTypes(commandTypes);
    },
    [deviceId, limitCommands],
  );

  const selectType = (type: string) => {
    const attributes: Attributes = Object.fromEntries(
      (commandAttributes[type] ?? []).map((attribute) => [
        attribute.key,
        emptyValues[attribute.type],
      ]),
    );
    setSavedId?.(0);
    setItem({ ...item, type, attributes });
  };

  const onToggle = (key: string) => {
    const [kind, value = ''] = key.split(':');
    if (kind === 'saved') {
      setSavedId?.(Number(value));
      setItem({});
    } else {
      selectType(value);
    }
  };

  const setAttribute = (key: string, value: AttributeValue) =>
    setItem({ ...item, attributes: { ...item.attributes, [key]: value } });

  const typeOption = (type: string) => ({
    key: `type:${type}`,
    title: t(prefixString('command', type)),
    group: deviceId && t('sharedType'),
  });
  // A saved command keeps its type, even when the server does not offer that type any more.
  const typeNames = new Set([...(types ?? []).map(({ type }) => type), item.type ?? '']);
  typeNames.delete('');

  return (
    <>
      <Field label={t('sharedType')} id={id}>
        <Combobox
          id={id}
          options={[
            ...(saved ?? []).map((command) => ({
              key: `saved:${command.id}`,
              title: command.description || t(prefixString('command', command.type)),
              group: t('sharedSavedCommands'),
            })),
            ...[...typeNames].map(typeOption),
          ]}
          selected={savedId ? [`saved:${savedId}`] : item.type ? [`type:${item.type}`] : []}
          onToggle={onToggle}
          loading={!types}
        />
      </Field>
      {!savedId && (
        <>
          {(commandAttributes[item.type ?? ''] ?? []).map(({ key, name, type }) => {
            const value = item.attributes?.[key];
            switch (type) {
              case 'boolean':
                return (
                  <CheckboxField
                    key={key}
                    label={name}
                    checked={value === true}
                    onChange={(checked) => setAttribute(key, checked)}
                  />
                );
              case 'number':
                return (
                  <NumberField
                    key={key}
                    label={name}
                    value={Number(value ?? 0)}
                    onChange={(number) => setAttribute(key, number)}
                  />
                );
              default:
                return (
                  <TextField
                    key={key}
                    label={name}
                    value={String(value ?? '')}
                    onChange={(text) => setAttribute(key, text)}
                  />
                );
            }
          })}
          {textEnabled && (
            <CheckboxField
              label={t('commandSendSms')}
              checked={item.textChannel}
              onChange={(textChannel) => setItem({ ...item, textChannel })}
            />
          )}
          {!item.textChannel && (
            <CheckboxField
              label={t('commandNoQueue')}
              checked={item.attributes?.noQueue === true}
              onChange={(noQueue) => setAttribute('noQueue', noQueue)}
            />
          )}
        </>
      )}
    </>
  );
}
