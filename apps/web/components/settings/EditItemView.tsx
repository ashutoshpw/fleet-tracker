// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState, type ReactNode } from 'react';
import { Skeleton } from '@/components/ui/skeleton';
import { api, type ResourceName, type Resources } from '@/lib/api';
import { useAsyncTask, useCatch } from '@/lib/hooks';
import type { TranslationKey } from '@/lib/i18n/types';
import { useItemId, useNavigate } from '@/lib/navigation';
import { FormPage } from './FormPage';

/** An item while it is edited. A new one has no ID and may lack anything that has a default. */
export type Draft<T> = Partial<T>;

interface Props<K extends ResourceName> {
  /** The API resource, such as `groups`. */
  endpoint: K;
  item: Draft<Resources[K]> | undefined;
  setItem: (item: Draft<Resources[K]>) => void;
  /** What a new item starts with. Default: only empty attributes. */
  defaultItem?: Draft<Resources[K]>;
  /** Whether the item can be saved. */
  valid: boolean;
  /** Called after saving, before the page goes back. Refresh the store here. */
  onItemSaved?: (item: Resources[K]) => Promise<unknown> | void;
  breadcrumbs: readonly [TranslationKey, ...TranslationKey[]];
  menu?: ReactNode;
  children: ReactNode;
}

/**
 * The page around the form of one item. Loads the item whose ID is in the address, or starts a new
 * one, and saves it. The page itself keeps the item in its state and draws the fields.
 */
export function EditItemView<K extends ResourceName>({
  endpoint,
  item,
  setItem,
  defaultItem,
  valid,
  onItemSaved,
  breadcrumbs,
  menu,
  children,
}: Props<K>) {
  const navigate = useNavigate();
  const id = useItemId();
  const [saving, setSaving] = useState(false);

  useAsyncTask(
    async ({ signal }) => {
      if (!item) {
        const initial = id
          ? await api.get(endpoint, id, signal)
          : (defaultItem ?? ({ attributes: {} } as unknown as Draft<Resources[K]>));
        if (!signal.aborted) {
          setItem(initial);
        }
      }
    },
    [id, item, endpoint, defaultItem, setItem],
  );

  const handleSave = useCatch(async () => {
    if (!item) {
      return;
    }
    setSaving(true);
    try {
      const saved = await (id
        ? api.update(endpoint, item as Resources[K])
        : api.create(endpoint, item));
      await onItemSaved?.(saved);
      navigate(-1);
    } finally {
      setSaving(false);
    }
  });

  return (
    <FormPage
      menu={menu}
      breadcrumbs={breadcrumbs}
      onSubmit={handleSave}
      valid={Boolean(item) && valid && !saving}
    >
      {item ? (
        children
      ) : (
        <div className="flex flex-col gap-4 rounded-md border bg-card p-4">
          <Skeleton className="h-4 w-32" />
          <Skeleton className="h-9" />
          <Skeleton className="h-9" />
          <Skeleton className="h-9" />
        </div>
      )}
    </FormPage>
  );
}
