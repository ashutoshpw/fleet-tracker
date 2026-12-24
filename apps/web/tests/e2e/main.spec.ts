import { expect, test, type Page } from '@playwright/test';

const email = process.env.FLEET_DEMO_EMAIL ?? 'admin@fleet.test';
const password = process.env.FLEET_DEMO_PASSWORD ?? 'admin';

interface Item {
  id: number;
  name: string;
}

const list = async <T>(page: Page, path: string): Promise<T[]> =>
  (await page.request.get(`/api/${path}`, { headers: { Accept: 'application/json' } })).json();

const findVan = async (page: Page) => {
  const [van] = await list<Item>(page, 'devices?uniqueId=demo-van-1');
  const [position] = await list<Item & { fixTime: string }>(page, `positions?deviceId=${van?.id}`);
  const time = Date.parse(position?.fixTime ?? '');
  const range = new URLSearchParams({
    from: new Date(time - 24 * 3600_000).toISOString(),
    to: new Date(time + 1000).toISOString(),
  });
  return { id: van?.id ?? 0, positionId: position?.id ?? 0, range };
};

let errors: string[];

test.beforeEach(async ({ page }) => {
  await page.request.post('/api/session', { form: { email, password } });
  errors = [];
  page.on('pageerror', (error) => errors.push(String(error)));
  page.on('console', (message) => {
    if (message.type() === 'error') {
      errors.push(message.text());
    }
  });
});

test.afterEach(() => expect(errors).toEqual([]));

/** Controls of the app appear once the base map has loaded. */
const mapControl = (page: Page, name: string) =>
  page.locator('.maplibregl-control-container').getByRole('button', { name, exact: true });

const expectNoOverflow = async (page: Page) => {
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - window.innerWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
};

test('the live map shows devices, a card, the filter and events', async ({
  page,
  isMobile,
}, testInfo) => {
  test.slow();
  const shot = (name: string) => page.screenshot({ path: testInfo.outputPath(`${name}.png`) });
  await page.goto('/');
  await expect(mapControl(page, 'Distance')).toBeVisible();
  await page.waitForLoadState('networkidle');
  await shot('map');
  await expectNoOverflow(page);

  if (isMobile) {
    await page.getByRole('searchbox', { name: 'Search Devices' }).fill('van');
    await shot('suggestions');
    await page.getByRole('searchbox', { name: 'Search Devices' }).fill('');
    await page.getByRole('button', { name: 'Show devices' }).click();
  }
  const devices = page.getByRole('list', { name: 'Devices' });
  await expect(devices.getByRole('button', { name: /Van 1/ })).toBeVisible();
  await shot('devices');

  await page.getByRole('button', { name: 'Filter' }).click();
  await shot('filter');
  await page.getByRole('combobox', { name: 'Groups' }).click();
  await page.getByRole('option', { name: 'Demo vans' }).click();
  await shot('filter-groups');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('filter-active')).toBeVisible();

  await devices.getByRole('button', { name: /Van 1/ }).click();
  const card = page.getByRole('region', { name: 'Van 1' });
  await expect(card).toBeInViewport({ ratio: 1 });
  // The map glides to the device.
  await page.waitForTimeout(1500);
  await page.waitForLoadState('networkidle');
  await shot('card');
  await card.getByRole('button', { name: 'Extra' }).click();
  await shot('card-extra');
  await page.keyboard.press('Escape');

  const header = await card.getByRole('heading').boundingBox();
  if (header && !isMobile) {
    await page.mouse.move(header.x + 5, header.y + 5);
    await page.mouse.down();
    await page.mouse.move(header.x + 105, header.y - 95, { steps: 4 });
    await page.mouse.up();
    const moved = await card.getByRole('heading').boundingBox();
    expect(Math.round((moved?.x ?? 0) - header.x)).toBe(100);
  }
  await card.getByRole('button', { name: 'Close' }).click();
  await expect(card).toHaveCount(0);

  await mapControl(page, 'Events').click();
  await expect(page.getByRole('dialog', { name: 'Events' })).toBeVisible();
  await shot('events');
});

test('the ruler measures between two clicks', async ({ page }, testInfo) => {
  await page.goto('/');
  await mapControl(page, 'Distance').click();
  const canvas = page.locator('.maplibregl-canvas');
  const box = (await canvas.boundingBox())!;
  await page.mouse.click(box.x + box.width * 0.6, box.y + box.height * 0.4);
  await page.mouse.click(box.x + box.width * 0.7, box.y + box.height * 0.6);
  await page.waitForLoadState('networkidle');
  await page.screenshot({ path: testInfo.outputPath('ruler.png') });
});

test('a geofence is drawn on the map', async ({ page }, testInfo) => {
  test.slow();
  await page.goto('/geofences');
  await expect(mapControl(page, 'Polygon')).toBeVisible();
  await page.waitForLoadState('networkidle');
  await page.screenshot({ path: testInfo.outputPath('geofences.png') });
  await page.getByRole('button', { name: 'Demo depot', exact: true }).click();
  await page.waitForTimeout(1500);
  await page.screenshot({ path: testInfo.outputPath('geofence-chosen.png') });

  const before = (await list<Item>(page, 'geofences')).map((it) => it.id);
  await mapControl(page, 'Polygon').click();
  const box = (await page.locator('.maplibregl-canvas').boundingBox())!;
  const click = (x: number, y: number) =>
    page.mouse.click(box.x + box.width * x, box.y + box.height * y);
  await click(0.3, 0.3);
  await click(0.7, 0.3);
  await click(0.5, 0.7);
  await page.screenshot({ path: testInfo.outputPath('geofence-drawing.png') });
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/settings\/geofence\/\d+$/);
  const added = (await list<Item & { area: string }>(page, 'geofences')).filter(
    (it) => !before.includes(it.id),
  );
  expect(added).toHaveLength(1);
  expect(added[0]?.area).toMatch(/^POLYGON \(\(/);
  await page.request.delete(`/api/geofences/${added[0]?.id}`);
});

test('a point of interest is placed on the map', async ({ page }, testInfo) => {
  await page.goto('/points');
  await mapControl(page, 'Add: Point of Interest').click();
  await page.screenshot({ path: testInfo.outputPath('points.png') });
  const box = (await page.locator('.maplibregl-canvas').boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await expect(page).toHaveURL(/\/settings\/point\/\d+$/);
  await page.request.delete(`/api/points/${page.url().split('/').at(-1)}`);
});

test('a route is replayed', async ({ page }, testInfo) => {
  const van = await findVan(page);
  await page.goto('/replay');
  await page.waitForLoadState('networkidle');
  await page.screenshot({ path: testInfo.outputPath('replay-filter.png') });
  await page.goto(`/replay?deviceId=${van.id}&${van.range}`);
  await expect(page.getByText(/^1\/\d+$/)).toBeVisible();
  await page.waitForLoadState('networkidle');
  await page.screenshot({ path: testInfo.outputPath('replay.png') });
  await page.getByRole('button', { name: 'Play' }).click();
  await expect(page.getByText(/^3\/\d+$/)).toBeVisible();
  await page.getByRole('button', { name: 'Pause' }).click();
  await page.getByRole('slider').press('End');
  await page.screenshot({ path: testInfo.outputPath('replay-end.png') });
  await expectNoOverflow(page);
});

test('the other pages open and fit the screen', async ({ page }, testInfo) => {
  test.slow();
  const van = await findVan(page);
  const events = await list<Item>(page, `reports/events?deviceId=${van.id}&${van.range}`);
  const pages = {
    position: `/position/${van.positionId}`,
    network: `/network/${van.positionId}`,
    event: `/event/${events[0]?.id}`,
    emulator: '/emulator',
    stream: `/stream?deviceId=${van.id}`,
  };
  for (const [name, path] of Object.entries(pages)) {
    await page.goto(path);
    await expect(page.getByRole('heading', { level: 1 })).not.toBeEmpty();
    await page.waitForLoadState('networkidle');
    await page.screenshot({ path: testInfo.outputPath(`${name}.png`) });
    await expectNoOverflow(page);
  }
});

test('Fleet can be installed', async ({ page }) => {
  await page.goto('/');
  const link = await page.locator('link[rel=manifest]').getAttribute('href');
  const manifest = await (await page.request.get(link!)).json();
  for (const { src } of manifest.icons as { src: string }[]) {
    expect((await page.request.get(src)).headers()['content-type']).toBe('image/png');
  }
  expect(await (await page.request.get('/sw.js')).text()).toContain('/service-worker.js?v=');
  expect((await page.request.get('/offline.html')).ok()).toBe(true);
});
