// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useState } from 'react';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import { messagesActions } from '@/store';

/** Sends a command, says what became of it and goes back. */
export const useSendCommand = (send: () => Promise<'sent' | 'queued'>) => {
  const t = useTranslation();
  const navigate = useNavigate();
  const [sending, setSending] = useState(false);

  const handleSend = useCatch(async () => {
    setSending(true);
    try {
      const result = await send();
      messagesActions.push({
        message: t(result === 'queued' ? 'commandQueued' : 'commandSent'),
        severity: 'success',
      });
      navigate(-1);
    } finally {
      setSending(false);
    }
  });
  return { sending, handleSend };
};
