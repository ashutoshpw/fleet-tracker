/** The report pages against a real server. See app.test.tsx for how to run it. */
import { afterAll, beforeAll, describe, expect, setDefaultTimeout, test } from 'bun:test';
import { get } from 'node:http';
import type { ComponentType } from 'react';
import { configure, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { AppShell } from '@/components/app/AppShell';
import { Providers } from '@/components/app/Providers';
import AuditPage from '@/features/reports/AuditPage';
import ChartReportPage from '@/features/reports/ChartReportPage';
import CombinedReportPage from '@/features/reports/CombinedReportPage';
import DeviceStatisticsPage from '@/features/reports/DeviceStatisticsPage';
import EventReportPage from '@/features/reports/EventReportPage';
import GeofenceReportPage from '@/features/reports/GeofenceReportPage';
import LogsPage from '@/features/reports/LogsPage';
import PositionsReportPage from '@/features/reports/PositionsReportPage';
import ScheduledPage from '@/features/reports/ScheduledPage';
import StatisticsPage from '@/features/reports/StatisticsPage';
import StopReportPage from '@/features/reports/StopReportPage';
import SummaryReportPage from '@/features/reports/SummaryReportPage';
import { api } from '@/lib/api';
import { useMessagesStore, useSessionStore } from '@/store';
import { appUrl, openPage, visited } from '../support/setup';

setDefaultTimeout(30_000);
configure({ asyncUtilTimeout: 5000 });

const email = process.env.FLEET_DEMO_EMAIL ?? 'admin@fleet.test';
const password = process.env.FLEET_DEMO_PASSWORD ?? 'admin';
const tracker = process.env.TRACCAR_TRACKER_URL ?? 'http://localhost:5055';
const socketUrl = process.env.TRACCAR_SOCKET_URL ?? 'ws://localhost:8082/api/socket';

const available = await fetch(`${appUrl}/api/server`).then(
  (response) => response.ok,
  () => false,
);

const hour = 3600 * 1000;
const day = 24 * hour;
const open = (path: string, query: Record<string, string>, Page: ComponentType) => {
  openPage(`${path}?${new URLSearchParams(query)}`);
  return render(
    <Providers>
      <AppShell>
        <Page />
      </AppShell>
    </Providers>,
  );
};
const messages = () => useMessagesStore.getState().messages.map((it) => it.message);
const rowOf = (element: HTMLElement) => within(element.closest('tr')!);

describe.skipIf(!available)('reports of a real server', () => {
  let van = '';
  let range = { from: '', to: '' };
  const { error } = console;

  beforeAll(async () => {
    process.env.NEXT_PUBLIC_FLEET_SOCKET_URL = socketUrl;
    // The map fails without WebGL. What matters ends up in the messages store.
    console.error = () => undefined;
    await api.session.login(email, password);
    const device = (await api.list('devices')).find((it) => it.uniqueId === 'demo-van-1');
    van = String(device?.id);
    // The demo drive can be days old, so the reports are asked for around its time.
    const events = await api.report<{ eventTime: string; type: string }>('events', {
      deviceId: van,
      type: 'deviceMoving',
      from: new Date(Date.now() - 60 * day).toISOString(),
      to: new Date().toISOString(),
    });
    const start = Date.parse(events[0]?.eventTime ?? '');
    range = {
      from: new Date(start - hour).toISOString(),
      to: new Date(start + 2 * hour).toISOString(),
    };
  });
  afterAll(() => {
    console.error = error;
  });

  test('events', async () => {
    open('/reports/events', { deviceId: van, ...range }, EventReportPage);
    const row = rowOf(await screen.findByText('Device moving'));
    expect(row.getByText('Van 1')).toBeTruthy();
    expect(row.getByRole('button', { name: 'Show on map' })).toBeTruthy();
    const actor = userEvent.setup();
    await actor.click(screen.getByRole('combobox', { name: 'Event Types' }));
    await actor.click(await screen.findByRole('option', { name: 'Alarm' }));
    expect(new URLSearchParams(window.location.search).getAll('eventType')).toEqual(['alarm']);
    expect(messages()).toEqual([]);
  });

  test('combined', async () => {
    open('/reports/combined', { deviceId: van, ...range }, CombinedReportPage);
    expect(await screen.findByText('Device stopped')).toBeTruthy();
    expect(screen.getAllByRole('cell', { name: 'Van 1' })).toHaveLength(1);
    expect(messages()).toEqual([]);
  });

  test('stops', async () => {
    open('/reports/stops', { deviceId: van, ...range }, StopReportPage);
    const [cell] = await screen.findAllByRole('cell', { name: 'Van 1' });
    expect(rowOf(cell!).getByText(/^\d+\.\d\d km$/)).toBeTruthy();
    expect(messages()).toEqual([]);
  });

  test('summary, daily and not', async () => {
    open('/reports/summary', { deviceId: van, daily: 'true', ...range }, SummaryReportPage);
    const [cell] = await screen.findAllByRole('cell', { name: 'Van 1' });
    expect(rowOf(cell!).getByText(/^\d+\.\d\d km$/)).toBeTruthy();
    expect(messages()).toEqual([]);
  });

  test('geofences', async () => {
    open('/reports/geofences', { deviceId: van, ...range }, GeofenceReportPage);
    // The demo geofence is not linked to a device, so an empty report is right as well.
    await waitFor(() => {
      const found = [...screen.queryAllByText('Van 1'), ...screen.queryAllByText('No data')];
      expect(found.length).toBeGreaterThan(0);
    });
    expect(messages()).toEqual([]);
  });

  test('positions', async () => {
    open('/reports/route', { deviceId: van, ...range }, PositionsReportPage);
    expect((await screen.findAllByText('28.61390°')).length).toBeGreaterThan(1);
    const actor = userEvent.setup();
    await actor.click(screen.getByRole('combobox', { name: 'Columns' }));
    await actor.click(await screen.findByRole('option', { name: 'Battery Level' }));
    expect(screen.getAllByText(/^\d+(\.\d+)?%$/).length).toBeGreaterThan(1);
    expect(messages()).toEqual([]);
  });

  test('chart', async () => {
    open('/reports/chart', { deviceId: van, ...range }, ChartReportPage);
    const chart = await screen.findByRole('slider', { name: 'Chart' });
    expect(chart.querySelector('path')?.getAttribute('d')?.length).toBeGreaterThan(200);
    expect(messages()).toEqual([]);
  });

  test('statistics and audit log', async () => {
    const now = {
      from: new Date(Date.now() - 23 * hour).toISOString(),
      to: new Date().toISOString(),
    };
    const server = open('/reports/statistics', now, StatisticsPage);
    await screen.findByRole('combobox', { name: 'Type' });
    server.unmount();
    const devices = open('/reports/device-statistics', now, DeviceStatisticsPage);
    expect(rowOf(await screen.findByText('Van 1')).getByText(/^\d+$/)).toBeTruthy();
    devices.unmount();
    open('/reports/audit', now, AuditPage);
    expect((await screen.findAllByText('login')).length).toBeGreaterThan(0);
    expect(messages()).toEqual([]);
  });

  test('a report is scheduled, listed and removed', async () => {
    const description = `Test ${Date.now()}`;
    const calendar = await api.create('calendars', {
      name: description,
      data: btoa(
        [
          'BEGIN:VCALENDAR',
          'VERSION:2.0',
          'PRODID:-//Fleet//Test//EN',
          'BEGIN:VEVENT',
          'UID:1',
          'DTSTAMP:20260101T000000Z',
          'DTSTART:20260101T000000Z',
          'DTEND:20260101T010000Z',
          'END:VEVENT',
          'END:VCALENDAR',
        ].join('\r\n'),
      ),
      attributes: {},
    });
    try {
      const actor = userEvent.setup();
      const stops = open('/reports/stops', { deviceId: van }, StopReportPage);
      await actor.click(await screen.findByRole('button', { name: 'Actions' }));
      await actor.click(await screen.findByRole('menuitem', { name: 'Schedule' }));
      await actor.type(await screen.findByLabelText('Description'), description);
      await actor.click(screen.getByRole('combobox', { name: 'Calendar' }));
      await actor.click(await screen.findByRole('option', { name: description }));
      await actor.click(screen.getByRole('button', { name: 'Schedule' }));
      await waitFor(() => expect(visited).toContain('/reports/scheduled'));
      stops.unmount();

      open('/reports/scheduled', {}, ScheduledPage);
      const row = rowOf((await screen.findAllByText(description))[0]!);
      expect(row.getByText('Stops')).toBeTruthy();
      await actor.click(row.getByRole('button', { name: 'Remove' }));
      await actor.click(
        within(await screen.findByRole('dialog')).getByRole('button', { name: 'Remove' }),
      );
      await waitFor(() => expect(screen.queryAllByText(description)).toHaveLength(0));
      expect(messages()).toEqual([]);
    } finally {
      await api.remove('calendars', calendar.id);
    }
  });

  test('logs show what a device sends', async () => {
    open('/reports/logs', {}, LogsPage);
    await waitFor(() => expect(useSessionStore.getState().socket).toBe(true));
    // A device of its own, so that the demo devices stay where they are.
    const uniqueId = `test-${Date.now()}`;
    const device = await api.create('devices', { name: uniqueId, uniqueId, attributes: {} });
    try {
      await waitFor(
        () => {
          // Not with fetch, which obeys the same-origin rule of a browser here.
          get(`${tracker}/?id=${uniqueId}&lat=1&lon=1`, (response) => response.resume());
          expect(screen.queryAllByText(uniqueId).length).toBeGreaterThan(0);
        },
        { interval: 500 },
      );
      const [cell] = screen.getAllByText(uniqueId);
      expect(rowOf(cell!).getByText('osmand')).toBeTruthy();
      expect(messages()).toEqual([]);
    } finally {
      await api.remove('devices', device.id);
    }
  });
});
