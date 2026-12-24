// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState, type ReactNode } from 'react';
import { QrCodeIcon } from 'lucide-react';
import { QRCode } from 'react-qr-code';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogFooter, DialogTitle } from '@/components/ui/dialog';
import { useTranslation } from '@/lib/i18n/provider';
import { useServer } from '@/store';
import { TextField } from './fields';
import { IconButton } from './IconButton';

interface Props {
  open: boolean;
  onClose: () => void;
  value: string;
  children?: ReactNode;
}

export function QrCodeDialog({ open, onClose, value, children }: Props) {
  const t = useTranslation();
  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent aria-describedby={undefined} className="sm:max-w-sm">
        <DialogTitle>{t('sharedQrCode')}</DialogTitle>
        {/* Scanners need dark on white with a quiet zone, whatever the theme. */}
        <div className="mx-auto w-fit rounded-md bg-white p-4">
          <QRCode value={value} size={192} title={t('sharedQrCode')} />
        </div>
        {children}
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            {t('sharedHide')}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Shows this server's address for a phone app to scan. */
export function ServerQrCodeDialog({ open, onClose }: Pick<Props, 'open' | 'onClose'>) {
  const t = useTranslation();
  const [serverUrl, setServerUrl] = useState(() => `${window.location.origin}/`);
  const [queryParams, setQueryParams] = useState('');

  return (
    <QrCodeDialog
      open={open}
      onClose={onClose}
      value={queryParams ? `${serverUrl}?${queryParams}` : serverUrl}
    >
      <TextField label={t('settingsServer')} value={serverUrl} onChange={setServerUrl} />
      <TextField label={t('commandConfiguration')} value={queryParams} onChange={setQueryParams} />
    </QrCodeDialog>
  );
}

/** Shows a one-time password key for an authenticator app to scan. */
export function TotpQrCodeButton({
  email,
  totpKey,
}: {
  email: string | null | undefined;
  totpKey: string | null | undefined;
}) {
  const t = useTranslation();
  const [open, setOpen] = useState(false);
  const title = useServer().attributes.title;

  if (!email || !totpKey) {
    return null;
  }

  const issuer = encodeURIComponent(title || 'Fleet');
  const uri = `otpauth://totp/${issuer}:${encodeURIComponent(email)}?secret=${encodeURIComponent(totpKey)}&issuer=${issuer}`;

  return (
    <>
      <IconButton label={t('sharedQrCode')} size="icon-xs" onClick={() => setOpen(true)}>
        <QrCodeIcon />
      </IconButton>
      <QrCodeDialog open={open} onClose={() => setOpen(false)} value={uri} />
    </>
  );
}
