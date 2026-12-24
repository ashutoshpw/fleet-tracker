// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useReducer, useState, type ReactNode } from 'react';
import { CircleAlertIcon, RotateCwIcon } from 'lucide-react';
import { Loader } from '@/components/common/Loader';
import { Alert } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { useAsyncTask } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { sessionActions, useSessionStore } from '@/store';

/** Loads the server settings before anything else, because every page depends on them. */
export function ServerProvider({ children }: { children: ReactNode }) {
  const t = useTranslation();
  const initialized = useSessionStore((state) => state.server !== null);
  const [error, setError] = useState<string | null>(null);
  const [attempt, retry] = useReducer((count: number) => count + 1, 0);

  useAsyncTask(
    async ({ signal }) => {
      void attempt;
      try {
        sessionActions.updateServer(await api.server(signal));
        setError(null);
      } catch (failure) {
        if (!signal.aborted) {
          setError(failure instanceof Error ? failure.message : String(failure));
        }
      }
    },
    [attempt],
  );

  if (initialized) {
    return children;
  }
  if (error === null) {
    return <Loader />;
  }
  return (
    <div className="mx-auto flex h-full max-w-lg items-center p-4">
      <Alert variant="destructive" className="items-center">
        <CircleAlertIcon />
        <span className="line-clamp-4 min-w-0 flex-1">{error || t('fleetSomethingWrong')}</span>
        <Button size="sm" variant="outline" onClick={retry}>
          <RotateCwIcon />
          {t('fleetTryAgain')}
        </Button>
      </Alert>
    </div>
  );
}
