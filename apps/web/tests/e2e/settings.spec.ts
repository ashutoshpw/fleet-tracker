import { expect, test, type Page } from '@playwright/test';

const email = process.env.FLEET_DEMO_EMAIL ?? 'admin@fleet.test';
const password = process.env.FLEET_DEMO_PASSWORD ?? 'admin';

/** A stock Traccar server has no organizations, and says so once per visit. */
const expectedFailure = /status of 404/;

const idOf = async (page: Page, path: string): Promise<number> => {
  const items: { id: number }[] = await (await page.request.get(`/api/${path}`)).json();
  return items[0]?.id ?? 0;
};

const lists = [
  'notifications',
  'devices',
  'groups',
  'drivers',
  'calendars',
  'attributes',
  'maintenances',
  'commands',
  'protocols',
  'users',
];

const findForms = async (page: Page): Promise<string[]> => {
  const device = await idOf(page, 'devices?keyword=Van%201');
  const group = await idOf(page, 'groups?keyword=Demo%20vans');
  const geofence = await idOf(page, 'geofences?keyword=Demo%20depot');
  const user: { id: number } = await (await page.request.get('/api/session')).json();
  return [
    'preferences',
    'server',
    'announcement',
    'notification',
    'driver',
    'calendar',
    'attribute',
    'maintenance',
    'command',
    'user',
    `device/${device}`,
    `device/${device}/connections`,
    `device/${device}/command`,
    `device/${device}/share`,
    `accumulators/${device}`,
    `group/${group}`,
    `group/${group}/connections`,
    `group/${group}/command`,
    `group/${group}/share`,
    `geofence/${geofence}`,
    `user/${user.id}`,
    `user/${user.id}/connections`,
  ];
};

const open = async (page: Page, path: string) => {
  await page.goto(`/settings/${path}`);
  await expect(page.getByRole('main')).toBeVisible();
  await page.waitForLoadState('networkidle');
  // Tables scroll inside the page. The page itself never scrolls sideways.
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - window.innerWidth,
  );
  expect(overflow, path).toBeLessThanOrEqual(0);
};

let errors: string[];

test.beforeEach(async ({ page }) => {
  await page.request.post('/api/session', { form: { email, password } });
  errors = [];
  page.on('pageerror', (error) => errors.push(String(error)));
  page.on('console', (message) => {
    if (message.type() === 'error' && !expectedFailure.test(message.text())) {
      errors.push(message.text());
    }
  });
});

test('every list opens', async ({ page }, testInfo) => {
  test.slow();
  for (const path of lists) {
    await open(page, path);
    await expect(page.getByRole('table')).toBeVisible();
    await page.screenshot({ path: testInfo.outputPath(`${path}.png`) });
  }
  expect(errors).toEqual([]);
});

test('every form opens, with all of its sections', async ({ page }, testInfo) => {
  test.slow();
  for (const path of await findForms(page)) {
    await open(page, path);
    const name =
      path.replaceAll(/\/\d+/g, '').replaceAll('/', '-') + (/\d/.test(path) ? '-item' : '');
    await page.screenshot({ path: testInfo.outputPath(`${name}.png`) });

    const closed = page.locator('form [data-slot=accordion-trigger][data-state=closed]');
    if (await closed.count()) {
      while (await closed.count()) {
        await closed.first().click();
      }
      await page.waitForLoadState('networkidle');
      const overflow = await page
        .locator('form')
        .evaluate((form) => form.scrollWidth - form.clientWidth);
      expect(overflow, path).toBeLessThanOrEqual(0);
      await page.screenshot({ path: testInfo.outputPath(`${name}-open.png`) });
      await page.locator('form [data-slot=accordion-trigger]').last().scrollIntoViewIfNeeded();
      await page.screenshot({ path: testInfo.outputPath(`${name}-end.png`) });
    }
  }
  expect(errors).toEqual([]);
});

test('a driver is added, found and removed', async ({ page, isMobile }, testInfo) => {
  const name = `Driver ${testInfo.project.name} ${Date.now()}`;
  await open(page, 'drivers');
  await page.getByRole('link', { name: 'Add' }).click();
  await page.getByLabel('Name', { exact: true }).fill(name);
  await page.getByLabel('Identifier').fill(name);
  await page.getByRole('button', { name: 'Save' }).click();
  await expect(page).toHaveURL(/\/settings\/drivers$/);

  await page.getByRole('searchbox').fill(name);
  const row = page.getByRole('row').filter({ hasText: name });
  await expect(row).toHaveCount(1);
  if (isMobile) {
    await row.getByRole('button', { name: 'Actions' }).click();
    await page.getByRole('menuitem', { name: 'Remove' }).click();
  } else {
    await row.getByRole('button', { name: 'Remove' }).click();
  }
  const dialog = page.getByRole('dialog');
  await page.screenshot({ path: testInfo.outputPath('remove.png') });
  await dialog.getByRole('button', { name: 'Remove' }).click();
  await expect(row).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('a long list can be searched and chosen from', async ({ page }, testInfo) => {
  await open(page, 'maintenance');
  await page.getByRole('combobox', { name: 'Type' }).click();
  await page.getByPlaceholder('Search').fill('odometer');
  await page.screenshot({ path: testInfo.outputPath('choose.png') });
  await page.getByRole('option', { name: 'Odometer', exact: true }).click();
  await expect(page.getByLabel(/^Start \(/)).toBeVisible();
  expect(errors).toEqual([]);
});
