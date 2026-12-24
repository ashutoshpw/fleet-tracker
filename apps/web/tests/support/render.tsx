import type { ReactElement } from 'react';
import { render } from '@testing-library/react';
import { TooltipProvider } from '@/components/ui/tooltip';
import { LocalizationProvider } from '@/lib/i18n/provider';
import type { Server, User } from '@/lib/types';
import { sessionActions } from '@/store';
import * as fixtures from './fixtures';

interface Options {
  server?: Partial<Server>;
  /** Null renders without a session. */
  user?: Partial<User> | null;
}

/** Renders a screen as the providers would, in English. */
export const renderScreen = (screen: ReactElement, { server, user }: Options = {}) => {
  sessionActions.updateServer(
    fixtures.server({ ...server, attributes: { language: 'en', ...server?.attributes } }),
  );
  if (user !== null) {
    sessionActions.updateUser(fixtures.user(user));
  }
  return render(
    <LocalizationProvider fallback={null}>
      <TooltipProvider>{screen}</TooltipProvider>
    </LocalizationProvider>,
  );
};
