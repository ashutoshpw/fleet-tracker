// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { CollectionActions } from '@/components/settings/CollectionActions';
import { useTranslation } from '@/lib/i18n/provider';
import { cn } from '@/lib/utils';

interface Props {
  items: readonly { id: number; name: string }[];
  selectedId: number | undefined;
  onSelect: (id: number) => void;
  /** The page that edits an item, without its ID. */
  editPath: string;
  /** The API path that removes an item, without its ID. */
  endpoint: string;
  onReload: () => void;
  readonly: boolean;
}

/** Names next to a map. A click shows the item on the map. */
export function ItemList({ items, selectedId, onSelect, ...actions }: Props) {
  const t = useTranslation();
  if (!items.length) {
    return <p className="p-6 text-center text-muted-foreground">{t('sharedNoData')}</p>;
  }
  return (
    <ul>
      {items.map((item) => (
        <li
          key={item.id}
          className={cn(
            'flex items-center border-b pe-2',
            item.id === selectedId && 'bg-sidebar-accent',
          )}
        >
          <button
            type="button"
            aria-current={item.id === selectedId || undefined}
            className="min-h-11 min-w-0 flex-1 truncate px-4 text-start outline-none hover:underline focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:ring-inset"
            onClick={() => onSelect(item.id)}
          >
            {item.name}
          </button>
          <CollectionActions itemId={item.id} itemName={item.name} {...actions} />
        </li>
      ))}
    </ul>
  );
}
