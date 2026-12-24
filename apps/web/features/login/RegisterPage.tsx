// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import Link from 'next/link';
import { LanguageSelect } from '@/components/login/LanguageSelect';
import { LoginLayout } from '@/components/login/LoginLayout';
import { RegisterForm } from '@/components/login/RegisterForm';
import { useTranslation } from '@/lib/i18n/provider';
import { useServer } from '@/store';

export default function RegisterPage() {
  const t = useTranslation();
  const { newServer } = useServer();
  return (
    <LoginLayout
      title={t('fleetCreateAccount')}
      description={newServer ? t('fleetFirstAccount') : undefined}
      options={<LanguageSelect />}
    >
      <RegisterForm />
      {!newServer && (
        <p className="text-muted-foreground">
          {t('fleetHaveAccount')}{' '}
          <Link
            href="/login"
            className="font-medium text-primary underline-offset-4 hover:underline"
          >
            {t('fleetSignIn')}
          </Link>
        </p>
      )}
    </LoginLayout>
  );
}
