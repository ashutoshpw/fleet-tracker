// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { PasswordField, TextField } from '@/components/common/fields';
import { TotpQrCodeButton } from '@/components/common/QrCodeDialog';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { useAsyncTask, useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import { messagesActions, sessionActions, useServer } from '@/store';
import { useFinishLogin } from './use-finish-login';

/** The first account of a server may use any name to sign in, such as `admin`. */
const emailPattern = /(.+)@(.+)\.(.{2,})/;

export function RegisterForm({ initialEmail = '' }: { initialEmail?: string }) {
  const t = useTranslation();
  const navigate = useNavigate();
  const finishLogin = useFinishLogin();
  const server = useServer();
  const { totpForce } = server.attributes;

  const [name, setName] = useState('');
  const [email, setEmail] = useState(initialEmail);
  const [password, setPassword] = useState('');
  const [totpKey, setTotpKey] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  useAsyncTask(
    async ({ signal }) => {
      if (totpForce) {
        setTotpKey(await api.totpKey(signal));
      }
    },
    [totpForce],
  );

  const handleSubmit = useCatch(async () => {
    setSubmitting(true);
    try {
      await api.register({ name, email, password, totpKey });
      messagesActions.push({ message: t('loginCreated'), severity: 'success' });
      sessionActions.updateServer({ ...server, newServer: false });
      // A one-time code is still needed when the account has a key. The login page asks for it.
      const outcome = totpKey ? null : await api.session.login(email, password);
      if (outcome && 'user' in outcome) {
        finishLogin(outcome.user);
      } else {
        navigate('/login');
      }
    } finally {
      setSubmitting(false);
    }
  });

  const complete = name && password && (server.newServer || emailPattern.test(email));

  return (
    <form
      className="flex flex-col gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        handleSubmit();
      }}
    >
      <TextField
        required
        label={t('sharedName')}
        name="name"
        autoComplete="name"
        autoFocus
        value={name}
        onChange={setName}
      />
      <TextField
        required
        label={t('userEmail')}
        name="email"
        type={server.newServer ? 'text' : 'email'}
        inputMode="email"
        autoComplete="email"
        value={email}
        onChange={setEmail}
      />
      <PasswordField
        required
        label={t('userPassword')}
        name="password"
        autoComplete="new-password"
        value={password}
        onChange={setPassword}
      />
      {totpForce && (
        <TextField
          required
          readOnly
          label={t('loginTotpKey')}
          name="totpKey"
          className="font-mono"
          value={totpKey}
          endAdornment={<TotpQrCodeButton email={email} totpKey={totpKey} />}
        />
      )}
      <Button type="submit" size="lg" disabled={submitting || !complete}>
        {t('fleetCreateAccount')}
      </Button>
    </form>
  );
}
