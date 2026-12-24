// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { TextField } from '@/components/common/fields';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogFooter, DialogTitle } from '@/components/ui/dialog';
import { api } from '@/lib/api';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';

/** Makes a sign-in token useless before it expires. */
export function RevokeTokenButton() {
  const t = useTranslation();
  const [open, setOpen] = useState(false);
  const [token, setToken] = useState('');

  const changeOpen = (next: boolean) => {
    setOpen(next);
    setToken('');
  };
  const handleRevoke = useCatch(async () => {
    await api.session.revokeToken(token.trim());
    changeOpen(false);
  });

  return (
    <>
      <Button variant="outline" onClick={() => changeOpen(true)}>
        {t('userRevokeToken')}
      </Button>
      <Dialog open={open} onOpenChange={changeOpen}>
        <DialogContent aria-describedby={undefined}>
          <DialogTitle>{t('userRevokeToken')}</DialogTitle>
          <TextField label={t('userToken')} value={token} onChange={setToken} autoFocus />
          <DialogFooter>
            <Button variant="outline" onClick={() => changeOpen(false)}>
              {t('sharedCancel')}
            </Button>
            <Button disabled={!token.trim()} onClick={handleRevoke}>
              {t('userRevokeToken')}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
