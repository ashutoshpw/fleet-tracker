// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useEffectEvent, useState } from 'react';
import Link from 'next/link';
import { InfoIcon, QrCodeIcon, XIcon } from 'lucide-react';
import { PasswordField, TextField } from '@/components/common/fields';
import { IconButton } from '@/components/common/IconButton';
import { ServerQrCodeDialog } from '@/components/common/QrCodeDialog';
import { LanguageSelect } from '@/components/login/LanguageSelect';
import { LoginLayout } from '@/components/login/LoginLayout';
import { RegisterForm } from '@/components/login/RegisterForm';
import { useFinishLogin } from '@/components/login/use-finish-login';
import { Alert } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { api, apiUrl } from '@/lib/api';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { isNativeEnvironment, loginTokenChannel, nativePostMessage } from '@/lib/native-interface';
import { usePersistedState } from '@/lib/use-persisted-state';
import { useServer } from '@/store';

type Step = 'email' | 'password' | 'register';

const linkClass =
  'rounded-sm font-medium text-primary underline-offset-4 outline-none hover:underline focus-visible:ring-[3px] focus-visible:ring-ring/50';

/** Signs in with email first. What comes next depends on whether the account exists. */
export function LoginPage({
  googleEnabled,
  signInError,
}: {
  googleEnabled: boolean;
  /** Why the sign-in through another service did not work. */
  signInError?: string;
}) {
  const t = useTranslation();
  const finishLogin = useFinishLogin();
  const server = useServer();
  const { announcement, registration, emailEnabled, openIdEnabled, openIdForce } = server;
  const openIdForced = openIdEnabled && openIdForce;
  const canRegister = registration || server.newServer;

  const [email, setEmail] = usePersistedState('loginEmail', '');
  const [step, setStep] = useState<Step>('email');
  const [password, setPassword] = useState('');
  const [code, setCode] = useState('');
  const [codeNeeded, setCodeNeeded] = useState(false);
  const [failed, setFailed] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [announcementShown, setAnnouncementShown] = useState(true);
  const [showQr, setShowQr] = useState(false);

  const changeStep = (next: Step) => {
    setStep(next);
    setPassword('');
    setCode('');
    setCodeNeeded(false);
    setFailed(false);
  };

  const handleEmail = useCatch(async () => {
    setSubmitting(true);
    try {
      const account = await api.lookupAccount(email);
      changeStep(account && !account.exists && canRegister ? 'register' : 'password');
    } finally {
      setSubmitting(false);
    }
  });

  const handlePassword = useCatch(async () => {
    setSubmitting(true);
    setFailed(false);
    try {
      const outcome = await api.session.login(email, password, code);
      if ('user' in outcome) {
        finishLogin(outcome.user);
      } else if (outcome.failed === 'code' && !codeNeeded) {
        setCodeNeeded(true);
      } else {
        setFailed(true);
      }
    } finally {
      setSubmitting(false);
    }
  });

  const handleToken = useEffectEvent((token: string) => {
    api.session.loginWithToken(token).then(
      (user) => (user ? finishLogin(user) : nativePostMessage('logout')),
      () => nativePostMessage('logout'),
    );
  });

  useEffect(() => {
    const unsubscribe = loginTokenChannel.subscribe((token) => handleToken(token));
    // Tells a phone app that it may send its token now.
    nativePostMessage('authentication');
    return unsubscribe;
  }, []);

  const title =
    step === 'register'
      ? t('fleetCreateAccount')
      : t('fleetSignInTitle').replace('{title}', server.attributes.title || 'Fleet');

  const chosenEmail = (
    <div className="flex items-center gap-2 rounded-md border bg-card px-3 py-2">
      <span className="min-w-0 flex-1 truncate">{email}</span>
      <button type="button" className={linkClass} onClick={() => changeStep('email')}>
        {t('fleetChangeEmail')}
      </button>
    </div>
  );

  return (
    <LoginLayout
      title={title}
      options={
        <>
          {!isNativeEnvironment() && (
            <IconButton label={t('sharedQrCode')} onClick={() => setShowQr(true)}>
              <QrCodeIcon />
            </IconButton>
          )}
          <LanguageSelect />
        </>
      }
    >
      {announcement && announcementShown && (
        <Alert>
          <InfoIcon />
          <span className="min-w-0 flex-1 whitespace-pre-line">{announcement}</span>
          <IconButton
            label={t('fleetClose')}
            size="icon-xs"
            onClick={() => setAnnouncementShown(false)}
          >
            <XIcon />
          </IconButton>
        </Alert>
      )}

      {signInError && step === 'email' && (
        <Alert variant="destructive">
          <InfoIcon />
          <span className="min-w-0 flex-1">
            {t(
              signInError === 'w3dev_unverified' ? 'fleetEmailNotVerified' : 'fleetSomethingWrong',
            )}
          </span>
        </Alert>
      )}

      {!openIdForced && step === 'email' && (
        <form
          className="flex flex-col gap-4"
          onSubmit={(event) => {
            event.preventDefault();
            handleEmail();
          }}
        >
          <TextField
            required
            label={t('userEmail')}
            name="email"
            inputMode="email"
            autoComplete="email"
            autoCapitalize="none"
            autoFocus
            value={email}
            onChange={setEmail}
          />
          <Button type="submit" size="lg" disabled={submitting || !email}>
            {t('fleetContinueWithEmail')}
          </Button>
        </form>
      )}

      {!openIdForced && step === 'password' && (
        <form
          className="flex flex-col gap-4"
          onSubmit={(event) => {
            event.preventDefault();
            handlePassword();
          }}
        >
          {chosenEmail}
          {/* Password managers look for the account name next to the password. */}
          <input type="hidden" name="email" value={email} autoComplete="username" />
          <PasswordField
            required
            label={t('userPassword')}
            name="password"
            autoComplete="current-password"
            autoFocus
            value={password}
            onChange={setPassword}
            error={failed}
            helperText={failed ? t('loginFailed') : undefined}
          />
          {codeNeeded && (
            <TextField
              required
              label={t('loginTotpCode')}
              name="code"
              inputMode="numeric"
              autoComplete="one-time-code"
              autoFocus
              value={code}
              onChange={(value) => setCode(value.replace(/\D/g, ''))}
              error={failed}
            />
          )}
          <Button
            type="submit"
            size="lg"
            disabled={submitting || !password || (codeNeeded && !code)}
          >
            {t('fleetSignIn')}
          </Button>
          <div className="flex flex-wrap justify-between gap-x-4 gap-y-2">
            {canRegister && (
              <span className="text-muted-foreground">
                {t('fleetNewHere')}{' '}
                <button type="button" className={linkClass} onClick={() => changeStep('register')}>
                  {t('fleetCreateAccount')}
                </button>
              </span>
            )}
            {emailEnabled && (
              <Link href="/reset-password" className={linkClass}>
                {t('fleetForgotPassword')}
              </Link>
            )}
          </div>
        </form>
      )}

      {!openIdForced && step === 'register' && (
        <>
          <RegisterForm initialEmail={email} />
          <p className="text-muted-foreground">
            {t('fleetHaveAccount')}{' '}
            <button type="button" className={linkClass} onClick={() => changeStep('password')}>
              {t('fleetSignIn')}
            </button>
          </p>
        </>
      )}

      {step === 'email' && (openIdEnabled || googleEnabled) && (
        <div className="flex flex-col gap-3">
          {!openIdForced && (
            <div className="flex items-center gap-3 text-xs text-muted-foreground before:h-px before:flex-1 before:bg-border after:h-px after:flex-1 after:bg-border">
              {t('fleetOr')}
            </div>
          )}
          {googleEnabled && !openIdForced && (
            <Button asChild variant="outline" size="lg">
              <a href={apiUrl('fleet/w3dev/login')}>{t('fleetContinueWithGoogle')}</a>
            </Button>
          )}
          {openIdEnabled && (
            <Button asChild variant="outline" size="lg">
              <a href={apiUrl('session/openid/auth')}>{t('loginOpenId')}</a>
            </Button>
          )}
        </div>
      )}

      {showQr && <ServerQrCodeDialog open onClose={() => setShowQr(false)} />}
    </LoginLayout>
  );
}
