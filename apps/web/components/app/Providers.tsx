'use client';

import { useSyncExternalStore, type ReactNode } from 'react';
import { Direction } from 'radix-ui';
import { Loader } from '@/components/common/Loader';
import { TooltipProvider } from '@/components/ui/tooltip';
import { LocalizationProvider, useLocalization } from '@/lib/i18n/provider';
import { ErrorBoundary } from './ErrorBoundary';
import { MessageHandler } from './MessageHandler';
import { NativeController } from './NativeController';
import { QueryParamsGate } from './QueryParamsGate';
import { ServerProvider } from './ServerProvider';
import { ThemeController } from './ThemeController';

const DirectionProvider = ({ children }: { children: ReactNode }) => (
  <Direction.Provider dir={useLocalization().direction}>{children}</Direction.Provider>
);

const subscribeNever = () => () => undefined;

/**
 * Everything below here runs in the browser only. The language, theme and session are known there
 * and not on the server, so pages may use `window` and local storage while they render.
 */
export function Providers({ children }: { children: ReactNode }) {
  const inBrowser = useSyncExternalStore(
    subscribeNever,
    () => true,
    () => false,
  );
  if (!inBrowser) {
    return <Loader />;
  }
  return (
    <ErrorBoundary>
      <LocalizationProvider fallback={<Loader />}>
        <DirectionProvider>
          <TooltipProvider delayDuration={500}>
            <ThemeController />
            <ServerProvider>
              <QueryParamsGate>{children}</QueryParamsGate>
              <NativeController />
            </ServerProvider>
            <MessageHandler />
          </TooltipProvider>
        </DirectionProvider>
      </LocalizationProvider>
    </ErrorBoundary>
  );
}
