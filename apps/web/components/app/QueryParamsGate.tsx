// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import type { ReactNode } from 'react';
import { usePathname } from 'next/navigation';
import { Loader } from '@/components/common/Loader';
import { api } from '@/lib/api';
import { useAsyncTask } from '@/lib/hooks';
import { isLanguage } from '@/lib/i18n/languages';
import { useLocalization } from '@/lib/i18n/provider';
import { generateLoginToken } from '@/lib/native-interface';
import { useQueryParams } from '@/lib/navigation';
import { devicesActions, reportError } from '@/store';

/** Pages with a `token` of their own, which is not for signing in. */
const ownTokenPages = ['/unsubscribe', '/reset-password'];

/**
 * Handles parameters that work on any page, then removes them from the address:
 * `locale`, `token` (signs in), `uniqueId` (selects a device) and `openid` (back from OpenID).
 */
export function QueryParamsGate({ children }: { children: ReactNode }) {
  const pathname = usePathname();
  const { setLocalLanguage } = useLocalization();
  const [params, setParams] = useQueryParams();

  const locale = params.get('locale');
  const token = ownTokenPages.includes(pathname) ? null : params.get('token');
  const uniqueId = params.get('uniqueId');
  const openid = params.get('openid');
  const pending = [locale, token, uniqueId, openid].some((value) => value !== null);

  useAsyncTask(
    async ({ signal }) => {
      if (!pending) {
        return;
      }
      if (locale !== null && isLanguage(locale)) {
        setLocalLanguage(locale);
      }
      try {
        if (token !== null) {
          await api.session.loginWithToken(token, signal);
        }
        if (uniqueId !== null) {
          const [device] = await api.list('devices', { uniqueId }, signal);
          if (device) {
            devicesActions.selectId(device.id);
          }
        }
        if (openid === 'success') {
          await generateLoginToken();
        }
      } catch (error) {
        if (!signal.aborted) {
          reportError(error);
        }
      }
      if (!signal.aborted) {
        const next = new URLSearchParams(params);
        ['locale', 'uniqueId', 'openid'].forEach((key) => next.delete(key));
        if (token !== null) {
          next.delete('token');
        }
        setParams(next);
      }
    },
    [pending, locale, token, uniqueId, openid, params, setParams, setLocalLanguage],
  );

  return pending ? <Loader /> : children;
}
