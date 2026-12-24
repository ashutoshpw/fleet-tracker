// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogFooter, DialogTitle } from '@/components/ui/dialog';
import { Toaster } from '@/components/ui/sonner';
import { useTranslation } from '@/lib/i18n/provider';
import { messagesActions, useMessagesStore } from '@/store';

/** The first line without Java class names, which Traccar puts in front of its error messages. */
export const summarizeMessage = (message: string): string =>
  message.includes('\n')
    ? (message.split('\n')[0] ?? '').replace(
        /^(?:(?:[\w$]+\.)*[\w$]+(?:Exception|Error)?:\s*)+/i,
        '',
      )
    : message;

/** Shows what other parts of the app put in the messages store. */
export function MessageHandler() {
  const t = useTranslation();
  const messages = useMessagesStore((state) => state.messages);
  const shown = useRef(new Set<number>());
  const [details, setDetails] = useState<string | null>(null);

  useEffect(() => {
    messages.forEach(({ key, message, severity, duration }) => {
      if (shown.current.has(key)) {
        return;
      }
      shown.current.add(key);
      const forget = () => {
        shown.current.delete(key);
        messagesActions.remove(key);
      };
      toast[severity](summarizeMessage(message) || t('errorGeneral'), {
        id: key,
        duration: duration ?? Infinity,
        onDismiss: forget,
        onAutoClose: forget,
        action: message.includes('\n')
          ? { label: t('sharedShowDetails'), onClick: () => setDetails(message) }
          : undefined,
      });
    });
  }, [messages, t]);

  return (
    <>
      <Toaster position="bottom-center" closeButton />
      <Dialog open={details !== null} onOpenChange={(open) => !open && setDetails(null)}>
        <DialogContent aria-describedby={undefined} className="sm:max-w-3xl">
          <DialogTitle>{t('sharedShowDetails')}</DialogTitle>
          <pre className="max-h-[60dvh] overflow-auto rounded-md bg-muted p-3 font-mono text-xs">
            {details}
          </pre>
          <DialogFooter>
            <Button variant="outline" onClick={() => setDetails(null)}>
              {t('sharedHide')}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
