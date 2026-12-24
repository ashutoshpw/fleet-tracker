import { useCallback } from 'react';
import { generateLoginToken } from '@/lib/native-interface';
import { useNavigate } from '@/lib/navigation';
import { takePostLogin } from '@/lib/post-login';
import type { User } from '@/lib/types';
import { sessionActions } from '@/store';

/** Opens the app for a user who has just signed in, on the page that was asked for. */
export const useFinishLogin = () => {
  const navigate = useNavigate();
  return useCallback(
    (user: User) => {
      void generateLoginToken();
      sessionActions.updateUser(user);
      navigate(takePostLogin(), { replace: true });
    },
    [navigate],
  );
};
