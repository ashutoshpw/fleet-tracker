import { expect, test } from 'bun:test';
import { screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { LoginPage } from '@/features/login/LoginPage';
import { useSessionStore } from '@/store';
import { fakeApi } from '../support/fake-api';
import { user } from '../support/fixtures';
import { renderScreen } from '../support/render';
import { visited } from '../support/setup';

const unauthorized =
  (headers = {}) =>
  () =>
    new Response('', { status: 401, headers });

const enterEmail = async () => {
  const actor = userEvent.setup();
  await actor.type(await screen.findByLabelText('Email'), 'ada@fleet.test');
  await actor.click(screen.getByRole('button', { name: 'Continue with Email' }));
  return actor;
};

test('an existing account is asked for its password and returns to the page it came from', async () => {
  const calls = fakeApi({
    'POST fleet/lookup': { exists: true, methods: ['password'] },
    'POST session': user(),
  });
  window.sessionStorage.setItem('postLogin', '/reports/trips');
  renderScreen(<LoginPage googleEnabled={false} />, { user: null });
  const actor = await enterEmail();
  await actor.type(await screen.findByLabelText('Password'), 'secret');
  await actor.click(screen.getByRole('button', { name: 'Sign in' }));
  await waitFor(() => expect(visited).toEqual(['/reports/trips']));
  expect(calls.at(-1)?.body).toEqual({ email: 'ada@fleet.test', password: 'secret' });
  expect(useSessionStore.getState().user?.name).toBe('Ada');
});

test('a new email address leads to registration', async () => {
  const calls = fakeApi({
    'POST fleet/lookup': { exists: false, methods: [] },
    'POST users': user(),
    'POST session': user(),
  });
  renderScreen(<LoginPage googleEnabled={false} />, { user: null });
  const actor = await enterEmail();
  await actor.type(await screen.findByLabelText('Name'), 'Ada');
  await actor.type(screen.getByLabelText('Password'), 'secret');
  await actor.click(screen.getByRole('button', { name: 'Create account' }));
  await waitFor(() => expect(visited).toEqual(['/']));
  expect(calls.find((call) => call.path === 'users')?.body).toEqual({
    name: 'Ada',
    email: 'ada@fleet.test',
    password: 'secret',
    totpKey: null,
  });
});

test('works with a server that has no account lookup', async () => {
  fakeApi({});
  renderScreen(<LoginPage googleEnabled={false} />, { user: null });
  await enterEmail();
  expect(await screen.findByLabelText('Password')).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Create account' })).toBeTruthy();
});

test('a wrong password and a missing one-time code are told apart', async () => {
  const answers: Record<string, unknown> = { 'POST session': unauthorized() };
  fakeApi(answers);
  renderScreen(<LoginPage googleEnabled={false} />, { user: null });
  const actor = await enterEmail();
  await actor.type(await screen.findByLabelText('Password'), 'secret');
  await actor.click(screen.getByRole('button', { name: 'Sign in' }));
  expect(await screen.findByText('Incorrect email address or password')).toBeTruthy();

  answers['POST session'] = unauthorized({ 'WWW-Authenticate': 'TOTP' });
  await actor.click(screen.getByRole('button', { name: 'Sign in' }));
  expect(await screen.findByLabelText('One-Time Password Code')).toBeTruthy();
  expect(screen.queryByText('Incorrect email address or password')).toBeNull();
});

test('other ways to sign in are only offered when they are set up', async () => {
  fakeApi({});
  const { unmount } = renderScreen(<LoginPage googleEnabled={false} />, { user: null });
  await screen.findByLabelText('Email');
  expect(screen.queryByText('Continue with Google')).toBeNull();
  unmount();

  renderScreen(<LoginPage googleEnabled />, { user: null, server: { openIdEnabled: true } });
  const google = await screen.findByText('Continue with Google');
  expect(google.closest('a')?.getAttribute('href')).toBe('/api/fleet/w3dev/login');
  expect(screen.getByText('Log In with OpenID')).toBeTruthy();
});

test('forced OpenID leaves no other way', async () => {
  fakeApi({});
  renderScreen(<LoginPage googleEnabled />, {
    user: null,
    server: { openIdEnabled: true, openIdForce: true },
  });
  expect(await screen.findByText('Log In with OpenID')).toBeTruthy();
  expect(screen.queryByLabelText('Email')).toBeNull();
  expect(screen.queryByText('Continue with Google')).toBeNull();
});
