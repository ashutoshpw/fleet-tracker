// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import type { ReactNode } from 'react';
import { usePathname } from 'next/navigation';
import { BottomMenu } from '@/components/common/BottomMenu';
import { Loader } from '@/components/common/Loader';
import { TermsDialog } from '@/components/common/TermsDialog';
import { api } from '@/lib/api';
import { useAsyncTask, useCatch, useDesktop } from '@/lib/hooks';
import { useNavigate } from '@/lib/navigation';
import { useFeatures } from '@/lib/permissions';
import { rememberPostLogin } from '@/lib/post-login';
import { sessionActions, useServer, useSessionStore } from '@/store';
import { CachingController } from './CachingController';
import { MotionController } from './MotionController';
import { SocketController } from './SocketController';
import { UpdateController } from './UpdateController';

/** The signed-in part of the app. Finds out who is signed in, or goes to the login page. */
export function AppShell({ children }: { children: ReactNode }) {
  const navigate = useNavigate();
  const pathname = usePathname();
  const desktop = useDesktop();
  const features = useFeatures();
  const { newServer, attributes } = useServer();
  const user = useSessionStore((state) => state.user);

  useAsyncTask(
    async ({ signal }) => {
      if (user || pathname === '/login') {
        return;
      }
      const current = await api.session.current(signal);
      if (current) {
        sessionActions.updateUser(current);
      } else if (!signal.aborted) {
        rememberPostLogin(pathname + window.location.search);
        navigate(newServer ? '/register' : '/login', { replace: true });
      }
    },
    [user, navigate, newServer, pathname],
  );

  const acceptTerms = useCatch(async () => {
    if (user) {
      const accepted = { ...user, attributes: { ...user.attributes, termsAccepted: true } };
      sessionActions.updateUser(await api.update('users', accepted));
    }
  });

  if (!user) {
    return <Loader />;
  }
  if (attributes.termsUrl && !user.attributes.termsAccepted) {
    return <TermsDialog open onCancel={() => navigate('/login')} onAccept={acceptTerms} />;
  }
  return (
    <>
      <SocketController />
      <CachingController />
      <MotionController />
      <UpdateController />
      <div className="flex h-full flex-col print:block print:h-auto">
        <main className="min-h-0 flex-1 overflow-auto print:overflow-visible">{children}</main>
        {!desktop && !features.disableTabs && <BottomMenu />}
      </div>
    </>
  );
}
