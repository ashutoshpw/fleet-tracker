'use client';

import { useState } from 'react';
import { TextField } from '@/components/common/fields';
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
import type { Tenant } from '@/lib/types';

interface Props {
  tenant: Tenant;
  onResult: (removed: boolean) => void;
}

/** Removes an organization and all it has. The name has to be typed, because nothing comes back. */
export function RemoveTenantDialog({ tenant, onResult }: Props) {
  const t = useTranslation();
  const [name, setName] = useState('');
  const [removing, setRemoving] = useState(false);

  const handleRemove = useCatch(async () => {
    setRemoving(true);
    try {
      await api.remove('fleet/tenants', tenant.id);
      onResult(true);
    } finally {
      setRemoving(false);
    }
  });

  return (
    <Dialog open onOpenChange={(open) => !open && onResult(false)}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t('fleetRemoveOrganization')}</DialogTitle>
          <DialogDescription>{t('fleetRemoveOrganizationHelp')}</DialogDescription>
        </DialogHeader>
        <TextField
          label={t('fleetTypeToConfirm').replace('{name}', () => tenant.name)}
          value={name}
          onChange={setName}
          autoComplete="off"
          autoFocus
        />
        <DialogFooter>
          <Button variant="outline" onClick={() => onResult(false)}>
            {t('sharedCancel')}
          </Button>
          <Button
            variant="destructive"
            disabled={removing || name.trim() !== tenant.name.trim()}
            onClick={handleRemove}
          >
            {t('sharedRemove')}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
