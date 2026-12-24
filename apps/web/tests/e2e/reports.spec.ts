import { expect, test, type Page } from '@playwright/test';

const email = process.env.FLEET_DEMO_EMAIL ?? 'admin@fleet.test';
const password = process.env.FLEET_DEMO_PASSWORD ?? 'admin';

const hour = 3600 * 1000;

/** The addresses of all report pages, filled with the last 24 hours of the demo devices. */
const findPages = async (page: Page) => {
  const devices: { id: number; uniqueId: string }[] = await (
    await page.request.get('/api/devices')
  ).json();
  const van = devices.find((device) => device.uniqueId === 'demo-van-1');
  const range = new URLSearchParams({
    from: new Date(Date.now() - 24 * hour + 60_000).toISOString(),
    to: new Date().toISOString(),
  });
  const one = `deviceId=${van?.id}&${range}`;
  const all = `deviceId=all&${range}`;
  return {
    combined: `/reports/combined?${all}`,
    events: `/reports/events?${all}`,
    geofences: `/reports/geofences?${all}`,
    trips: `/reports/trips?${all}`,
    stops: `/reports/stops?${all}`,
    summary: `/reports/summary?${all}&daily=true`,
    chart: `/reports/chart?${one}`,
    route: `/reports/route?${one}`,
    statistics: `/reports/statistics?${range}`,
    'device-statistics': `/reports/device-statistics?${range}`,
    audit: `/reports/audit?${range}`,
    scheduled: '/reports/scheduled',
    logs: '/reports/logs',
  };
};

test.beforeEach(async ({ page }) => {
  await page.request.post('/api/session', { form: { email, password } });
});

test('every report opens without console errors and fits the screen', async ({
  page,
}, testInfo) => {
  test.slow();
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(String(error)));
  page.on('console', (message) => {
    if (message.type() === 'error') {
      errors.push(message.text());
    }
  });
  for (const [name, path] of Object.entries(await findPages(page))) {
    await page.goto(path);
    await expect(page.getByRole('main')).toBeVisible();
    await page.waitForLoadState('networkidle');
    await page.screenshot({ path: testInfo.outputPath(`${name}.png`) });
    // Tables scroll inside the page. The page itself never scrolls sideways.
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - window.innerWidth,
    );
    expect(overflow, name).toBeLessThanOrEqual(0);
  }
  expect(errors).toEqual([]);
});

test('a row opens the map', async ({ page }, testInfo) => {
  const pages = await findPages(page);
  for (const name of ['events', 'trips', 'stops', 'route'] as const) {
    await page.goto(pages[name]);
    await page.getByRole('button', { name: 'Show on map' }).first().click();
    await expect(page.locator('.maplibregl-canvas')).toBeVisible();
    await page.waitForLoadState('networkidle');
    await page.screenshot({ path: testInfo.outputPath(`${name}-map.png`) });
  }
});

test('the chart follows the pointer and zooms in', async ({ page }, testInfo) => {
  const pages = await findPages(page);
  await page.goto(pages.chart);
  const chart = page.getByRole('slider', { name: 'Chart' });
  await expect(chart).toBeVisible();
  await page.getByRole('combobox', { name: 'Chart Type' }).click();
  await page.getByRole('option', { name: 'Battery Level' }).click();
  await page.keyboard.press('Escape');
  await expect(chart.locator('section')).toHaveCount(2);

  await chart.hover();
  await expect(chart.getByText(/^\d+(\.\d+)?%$/)).toBeVisible();
  await page.screenshot({ path: testInfo.outputPath('chart-hover.png') });

  const start = page.getByRole('slider', { name: 'From' });
  const before = Number(await start.getAttribute('aria-valuenow'));
  await start.focus();
  for (let step = 0; step < 10; step += 1) {
    await page.keyboard.press('ArrowRight');
  }
  expect(Number(await start.getAttribute('aria-valuenow'))).toBeGreaterThan(before);
  await page.screenshot({ path: testInfo.outputPath('chart-zoom.png') });
});

test('a report is saved as Excel and PDF', async ({ page }) => {
  const pages = await findPages(page);
  await page.goto(pages.stops);
  await expect(page.getByRole('cell', { name: 'Van 1' }).first()).toBeVisible();
  for (const format of ['XLSX', 'PDF']) {
    await page.getByRole('button', { name: 'Actions', exact: true }).first().click();
    const download = page.waitForEvent('download');
    await page.getByRole('menuitem', { name: `Export (${format})` }).click();
    expect((await download).suggestedFilename()).toBe(`stops.${format.toLowerCase()}`);
  }
});
