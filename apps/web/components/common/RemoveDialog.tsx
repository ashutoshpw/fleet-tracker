// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { api } from '@/lib/api';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';

interface Props {
  open: boolean;
  /** An API path without the ID, such as `groups`. */
  endpoint: string;
  itemId: number | string;
  /** Shown under the question, so that it is clear what goes away. */
  itemName?: string;
  onResult: (removed: boolean) => void;
}

export function RemoveDialog({ open, endpoint, itemId, itemName, onResult }: Props) {
  const t = useTranslation();
  const [removing, setRemoving] = useState(false);

  const handleRemove = useCatch(async () => {
    setRemoving(true);
    try {
      await api.remove(endpoint, itemId);
      onResult(true);
    } finally {
      setRemoving(false);
    }
  });

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onResult(false)}>
      <DialogContent
        className="sm:max-w-sm"
        {...(itemName ? {} : { 'aria-describedby': undefined })}
      >
        <DialogHeader>
          <DialogTitle>{t('sharedRemoveConfirm')}</DialogTitle>
          {itemName && <DialogDescription>{itemName}</DialogDescription>}
        </DialogHeader>
        <DialogFooter>
          <Button variant="outline" onClick={() => onResult(false)}>
            {t('sharedCancel')}
          </Button>
          <Button variant="destructive" disabled={removing} onClick={handleRemove}>
            {t('sharedRemove')}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
