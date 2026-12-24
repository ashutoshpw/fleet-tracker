// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { useSearchParams } from 'next/navigation';
import { LoginLayout } from '@/components/login/LoginLayout';
import { Button } from '@/components/ui/button';
import { Skeleton } from '@/components/ui/skeleton';
import { api } from '@/lib/api';
import { useAsyncTask, useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import type { Notification } from '@/lib/types';
import { prefixString } from '@/lib/util/string-utils';

/** Lists the notifications behind an email's unsubscribe link, without signing in. */
export default function UnsubscribePage() {
  const t = useTranslation();
  const token = useSearchParams().get('token') ?? '';
  const [items, setItems] = useState<Notification[] | null>(null);

  useAsyncTask(
    async ({ signal }) =>
      setItems(await api.json<Notification[]>('unsubscribe', { query: { token }, signal })),
    [token],
  );

  const handleRemove = useCatch(async (id: number) => {
    await api.send(`unsubscribe/${id}`, { method: 'DELETE', query: { token } });
    setItems((previous) => previous?.filter((item) => item.id !== id) ?? null);
  });

  return (
    <LoginLayout title={t('sharedNotifications')}>
      <ul className="divide-y rounded-md border bg-card">
        {items === null &&
          Array.from({ length: 3 }, (_, index) => (
            <li key={index} className="p-3">
              <Skeleton className="h-4" />
            </li>
          ))}
        {items?.length === 0 && <li className="p-3 text-muted-foreground">{t('sharedNoData')}</li>}
        {items?.map((item) => (
          <li key={item.id} className="flex items-center gap-3 py-2 ps-3 pe-2">
            <span className="min-w-0 flex-1 truncate">
              {item.description || t(prefixString('event', item.type))}
            </span>
            <Button variant="ghost" size="sm" onClick={() => handleRemove(item.id)}>
              {t('sharedRemove')}
            </Button>
          </li>
        ))}
      </ul>
    </LoginLayout>
  );
}
