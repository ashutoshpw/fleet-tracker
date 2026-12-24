// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { EllipsisVerticalIcon, PencilIcon, Trash2Icon, type LucideIcon } from 'lucide-react';
import { IconButton } from '@/components/common/IconButton';
import { RemoveDialog } from '@/components/common/RemoveDialog';
import { Button } from '@/components/ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { usePhone } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';

export interface CollectionAction {
  key: string;
  title: string;
  icon: LucideIcon;
  handler: (itemId: number) => void;
}

interface Props {
  itemId: number;
  /** Shown when the user is asked whether to remove the item. */
  itemName?: string;
  /** The page that edits an item, without its ID. Leave it out if items cannot be edited. */
  editPath?: string;
  /** The API path that removes an item, without its ID. Leave it out if items cannot be removed. */
  endpoint?: string;
  /** Called after the item was removed. */
  onReload?: () => void;
  customActions?: readonly CollectionAction[];
  readonly?: boolean;
}

/** The buttons at the end of a table row. On phones they are in a menu. */
export function CollectionActions({
  itemId,
  itemName,
  editPath,
  endpoint,
  onReload,
  customActions = [],
  readonly = false,
}: Props) {
  const t = useTranslation();
  const navigate = useNavigate();
  const phone = usePhone();
  const [removing, setRemoving] = useState(false);

  const actions = [
    ...customActions.map((action) => ({ ...action, handler: () => action.handler(itemId) })),
    ...(!readonly && editPath
      ? [
          {
            key: 'edit',
            title: t('sharedEdit'),
            icon: PencilIcon,
            handler: () => navigate(`${editPath}/${itemId}`),
          },
        ]
      : []),
    ...(!readonly && endpoint
      ? [
          {
            key: 'remove',
            title: t('sharedRemove'),
            icon: Trash2Icon,
            handler: () => setRemoving(true),
          },
        ]
      : []),
  ];

  if (!actions.length) {
    return null;
  }
  return (
    <>
      {phone ? (
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button variant="ghost" size="icon-sm" aria-label={t('fleetActions')}>
              <EllipsisVerticalIcon />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            {actions.map(({ key, title, icon: Icon, handler }) => (
              <DropdownMenuItem
                key={key}
                variant={key === 'remove' ? 'destructive' : 'default'}
                onSelect={handler}
              >
                <Icon />
                {title}
              </DropdownMenuItem>
            ))}
          </DropdownMenuContent>
        </DropdownMenu>
      ) : (
        <div className="flex justify-end">
          {actions.map(({ key, title, icon: Icon, handler }) => (
            <IconButton key={key} label={title} className="text-muted-foreground" onClick={handler}>
              <Icon />
            </IconButton>
          ))}
        </div>
      )}
      {endpoint && (
        <RemoveDialog
          open={removing}
          endpoint={endpoint}
          itemId={itemId}
          itemName={itemName}
          onResult={(removed) => {
            setRemoving(false);
            if (removed) {
              onReload?.();
            }
          }}
        />
      )}
    </>
  );
}
