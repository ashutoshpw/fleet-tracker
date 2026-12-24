// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useId, useState, type ReactNode } from 'react';
import { api } from '@/lib/api';
import { useAsyncTask, useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { messagesActions } from '@/store';
import { Combobox } from './Combobox';
import { Field } from './fields';

interface Item {
  id: number;
  name?: string;
}

interface Props<T extends Item> {
  label: ReactNode;
  /** Everything that can be linked, such as `geofences`. */
  endpointAll: string;
  /** What is linked now, such as `geofences?deviceId=1`. */
  endpointLinked: string;
  /** The object that gets the links. */
  baseId: number;
  /** The name of its ID in a permission, such as `deviceId`. */
  keyBase: string;
  /** The name of the linked ID, such as `geofenceId`. */
  keyLink: string;
  titleGetter?: (item: T) => string;
}

/** Links other objects to one object. Each change is saved at once. Lists load on first use. */
export function LinkField<T extends Item>({
  label,
  endpointAll,
  endpointLinked,
  baseId,
  keyBase,
  keyLink,
  titleGetter = (item) => item.name ?? '',
}: Props<T>) {
  const t = useTranslation();
  const id = useId();
  const [active, setActive] = useState(false);
  const [items, setItems] = useState<T[]>();
  const [linked, setLinked] = useState<number[]>();

  useAsyncTask(
    async ({ signal }) => {
      if (active) {
        const [all, current] = await Promise.all([
          api.json<T[]>(endpointAll, { signal }),
          api.json<T[]>(endpointLinked, { signal }),
        ]);
        setItems(all);
        setLinked(current.map((item) => item.id));
      }
    },
    [active, endpointAll, endpointLinked],
  );

  const save = async (added: number[], removed: number[]) => {
    const permission = (linkId: number) => ({ [keyBase]: baseId, [keyLink]: linkId });
    await Promise.all([
      ...added.map((linkId) => api.permissions.add(permission(linkId))),
      ...removed.map((linkId) => api.permissions.remove(permission(linkId))),
    ]);
    setLinked((previous = []) => [...previous.filter((it) => !removed.includes(it)), ...added]);
    messagesActions.push({ message: t('sharedSaved'), severity: 'success' });
  };

  const onToggle = useCatch(async (key: string) => {
    const linkId = Number(key);
    await (linked?.includes(linkId) ? save([], [linkId]) : save([linkId], []));
  });
  const onClear = useCatch(async () => save([], linked ?? []));

  const ready = items && linked;

  return (
    <Field label={label} id={id}>
      <Combobox
        id={id}
        multiple
        options={ready ? items.map((it) => ({ key: String(it.id), title: titleGetter(it) })) : []}
        selected={ready ? linked.map(String) : []}
        onToggle={onToggle}
        onClear={onClear}
        onOpenChange={(open) => open && setActive(true)}
        placeholder={active ? '' : t('reportShow')}
        loading={!ready}
      />
    </Field>
  );
}
