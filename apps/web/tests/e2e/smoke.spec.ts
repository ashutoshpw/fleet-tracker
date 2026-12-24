import { expect, test } from '@playwright/test';

const email = process.env.FLEET_DEMO_EMAIL ?? 'admin@fleet.test';
const password = process.env.FLEET_DEMO_PASSWORD ?? 'admin';

/** Every finished page. Add yours here. */
const pages = ['/', '/settings/groups', '/settings/group', '/reports/trips'];

/** Refused sign-ins, and the account lookup that a stock Traccar server does not have. */
const expectedFailure = /status of 40[14]/;

test('signs in and opens every page without console errors', async ({ page }, testInfo) => {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(String(error)));
  page.on('console', (message) => {
    if (message.type() === 'error' && !expectedFailure.test(message.text())) {
      errors.push(message.text());
    }
  });

  await page.goto('/');
  await expect(page).toHaveURL(/\/login$/);
  await page.screenshot({ path: testInfo.outputPath('login.png') });
  await page.getByLabel('Email').fill(email);
  await page.getByRole('button', { name: 'Continue with Email' }).click();
  await page.getByLabel('Password', { exact: true }).fill(password);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page).toHaveURL(/\/$/);

  for (const path of pages) {
    await page.goto(path);
    await expect(page.getByRole('main')).toBeVisible();
    await page.waitForLoadState('networkidle');
    const name = path.replaceAll('/', '-').slice(1) || 'map';
    await page.screenshot({ path: testInfo.outputPath(`${name}.png`) });
  }
  expect(errors).toEqual([]);
});
