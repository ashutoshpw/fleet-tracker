// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useEffectEvent } from 'react';
import { toast } from 'sonner';
import { useTranslation } from '@/lib/i18n/provider';
import { useServer } from '@/store';

const defaultInterval = 60 * 60 * 1000;
const toastId = 'update-available';

/**
 * Registers the service worker, which makes the app installable, and offers to reload when a new
 * version has been deployed. The new worker waits until the user agrees, because taking over
 * reloads every open tab.
 */
export function UpdateController() {
  const t = useTranslation();
  const interval = useServer().attributes.serviceWorkerUpdateInterval || defaultInterval;

  const offerUpdate = useEffectEvent((worker: ServiceWorker) => {
    toast.info(t('settingsUpdateAvailable'), {
      id: toastId,
      duration: Infinity,
      action: { label: t('fleetReload'), onClick: () => worker.postMessage('skip-waiting') },
    });
  });

  useEffect(() => {
    // Development builds change all the time and must never come out of a cache.
    if (process.env.NODE_ENV !== 'production' || !('serviceWorker' in navigator)) {
      return undefined;
    }
    const { serviceWorker } = navigator;
    let controlled = Boolean(serviceWorker.controller);
    const controller = new AbortController();
    const { signal } = controller;
    let timer: ReturnType<typeof setInterval> | undefined;

    const onTakeover = () => {
      // The very first worker also takes over the page. That is no reason to reload.
      if (controlled) {
        window.location.reload();
      }
      controlled = true;
    };
    const watch = (registration: ServiceWorkerRegistration) => {
      const { installing: worker } = registration;
      worker?.addEventListener(
        'statechange',
        () => {
          if (worker.state === 'installed' && serviceWorker.controller) {
            offerUpdate(worker);
          }
        },
        { signal },
      );
    };
    const register = async () => {
      const registration = await serviceWorker.register('/sw.js');
      if (signal.aborted) {
        return;
      }
      if (registration.waiting && serviceWorker.controller) {
        offerUpdate(registration.waiting);
      }
      registration.addEventListener('updatefound', () => watch(registration), { signal });
      timer = setInterval(() => {
        if (navigator.onLine && !registration.installing) {
          registration.update().catch(() => undefined);
        }
      }, interval);
    };

    serviceWorker.addEventListener('controllerchange', onTakeover, { signal });
    // The app works without it, for example in a private window that forbids it.
    register().catch((error: unknown) => console.warn('No service worker:', error));

    return () => {
      controller.abort();
      clearInterval(timer);
    };
  }, [interval]);

  return null;
}
