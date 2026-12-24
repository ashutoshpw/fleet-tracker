// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogTitle,
} from '@/components/ui/dialog';
import { useTranslation } from '@/lib/i18n/provider';
import { useServer } from '@/store';

interface Props {
  open: boolean;
  onCancel: () => void;
  onAccept: () => void;
}

export function TermsDialog({ open, onCancel, onAccept }: Props) {
  const t = useTranslation();
  const { termsUrl, privacyUrl } = useServer().attributes;
  const links = [
    { url: termsUrl, title: t('userTerms') },
    { url: privacyUrl, title: t('userPrivacy') },
  ];

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onCancel()}>
      <DialogContent>
        <DialogTitle>{t('userTerms')}</DialogTitle>
        <DialogDescription>{t('userTermsPrompt')}</DialogDescription>
        <ul className="flex flex-col gap-1">
          {links.map(
            ({ url, title }) =>
              url && (
                <li key={title}>
                  <Button asChild variant="link" className="h-auto p-0">
                    <a href={url} target="_blank" rel="noreferrer">
                      {title}
                    </a>
                  </Button>
                </li>
              ),
          )}
        </ul>
        <DialogFooter>
          <Button variant="outline" onClick={onCancel}>
            {t('sharedCancel')}
          </Button>
          <Button onClick={onAccept}>{t('sharedAccept')}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
