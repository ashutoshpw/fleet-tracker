// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogFooter, DialogTitle } from '@/components/ui/dialog';
import { api } from '@/lib/api';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';

/** Restarts the server after asking. Nobody can use it until it is back. */
export function RebootButton() {
  const t = useTranslation();
  const [open, setOpen] = useState(false);

  // The server often stops before it has answered. The failure that is shown then is expected.
  const handleReboot = useCatch(async () => {
    setOpen(false);
    await api.send('server/reboot', { method: 'POST' });
  });

  return (
    <>
      <Button
        variant="outline"
        className="text-destructive hover:text-destructive"
        onClick={() => setOpen(true)}
      >
        {t('serverReboot')}
      </Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent aria-describedby={undefined} className="sm:max-w-sm">
          <DialogTitle>{t('serverReboot')}?</DialogTitle>
          <DialogFooter>
            <Button variant="outline" onClick={() => setOpen(false)}>
              {t('sharedCancel')}
            </Button>
            <Button variant="destructive" onClick={handleReboot}>
              {t('serverReboot')}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
