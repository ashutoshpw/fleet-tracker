// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import Link from 'next/link';
import { useSearchParams } from 'next/navigation';
import { PasswordField, TextField } from '@/components/common/fields';
import { LoginLayout } from '@/components/login/LoginLayout';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import { messagesActions } from '@/store';

/** Asks for an email address. With the `token` from that email it asks for the new password. */
export default function ResetPasswordPage() {
  const t = useTranslation();
  const navigate = useNavigate();
  const token = useSearchParams().get('token');

  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [submitting, setSubmitting] = useState(false);

  const handleSubmit = useCatch(async () => {
    setSubmitting(true);
    try {
      await (token ? api.password.update(token, password) : api.password.reset(email));
      messagesActions.push({
        message: t(token ? 'loginUpdateSuccess' : 'loginResetSuccess'),
        severity: 'success',
      });
      navigate('/login');
    } finally {
      setSubmitting(false);
    }
  });

  return (
    <LoginLayout title={t('loginReset')}>
      <form
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault();
          handleSubmit();
        }}
      >
        {token ? (
          <PasswordField
            required
            label={t('userPassword')}
            name="password"
            autoComplete="new-password"
            autoFocus
            value={password}
            onChange={setPassword}
          />
        ) : (
          <TextField
            required
            type="email"
            label={t('userEmail')}
            name="email"
            autoComplete="email"
            autoFocus
            value={email}
            onChange={setEmail}
          />
        )}
        <Button type="submit" size="lg" disabled={submitting || !(token ? password : email)}>
          {t('loginReset')}
        </Button>
        <Button asChild variant="ghost">
          <Link href="/login">{t('sharedCancel')}</Link>
        </Button>
      </form>
    </LoginLayout>
  );
}
