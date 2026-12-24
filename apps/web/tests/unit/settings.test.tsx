import { expect, test } from 'bun:test';
import { useState } from 'react';
import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { LinkField } from '@/components/common/LinkField';
import { EditAttributesAccordion } from '@/components/settings/EditAttributesAccordion';
import GroupPage from '@/features/settings/GroupPage';
import GroupsPage from '@/features/settings/GroupsPage';
import type { Attributes } from '@/lib/types';
import { useGroupsStore, useMessagesStore } from '@/store';
import { fakeApi } from '../support/fake-api';
import { renderScreen } from '../support/render';
import { openPage, visited } from '../support/setup';

const group = (id: number, name: string, groupId = 0) => ({ id, name, groupId, attributes: {} });

test('the list shows items, their actions and removes one after asking', async () => {
  let items = [group(1, 'North'), group(2, 'South')];
  const calls = fakeApi({
    'GET groups': () => items,
    'DELETE groups/2': () => {
      items = [group(1, 'North')];
      return new Response(null, { status: 204 });
    },
  });
  openPage('/settings/groups');
  renderScreen(<GroupsPage />);
  const actor = userEvent.setup();
  const row = (await screen.findByText('South')).closest('tr')!;
  await actor.click(within(row).getByRole('button', { name: 'Remove' }));
  expect(screen.getByText('Remove item?')).toBeTruthy();
  await actor.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Remove' }));
  await waitFor(() => expect(screen.queryAllByText('South').length).toBe(0));
  expect(calls.map(({ path }) => path)).toContain('groups?limit=50&offset=0');
});

test('restrictions hide what the user may not do', async () => {
  fakeApi({ 'GET groups': [group(1, 'North')] });
  openPage('/settings/groups');
  renderScreen(<GroupsPage />, {
    user: { limitCommands: true },
    server: { attributes: { disableShare: true } },
  });
  await screen.findByText('North');
  expect(screen.queryByRole('button', { name: 'Command' })).toBeNull();
  expect(screen.queryByRole('button', { name: 'Share' })).toBeNull();
  expect(screen.getByRole('button', { name: 'Connections' })).toBeTruthy();
});

test('an existing item is loaded, changed and saved', async () => {
  const calls = fakeApi({
    'GET groups/2': group(2, 'South', 1),
    'GET groups': [group(1, 'North'), group(2, 'South', 1)],
    'PUT groups/2': (call: { body: unknown }) => call.body,
  });
  openPage('/settings/group/2', { id: '2' });
  renderScreen(<GroupPage />);
  const actor = userEvent.setup();
  const name = await screen.findByLabelText('Name');
  await actor.clear(name);
  expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Save' }).disabled).toBe(true);
  await actor.type(name, 'South 2');
  await actor.click(screen.getByRole('button', { name: 'Extra' }));
  await actor.click(await screen.findByRole('button', { name: 'Clear' }));
  await actor.click(screen.getByRole('button', { name: 'Save' }));
  await waitFor(() => expect(visited).toEqual(['back']));
  expect(calls.find((call) => call.method === 'PUT')?.body).toEqual(group(2, 'South 2', 0));
  expect(Object.keys(useGroupsStore.getState().items)).toEqual(['1', '2']);
});

test('a new item is created, and a failure is shown without leaving the page', async () => {
  fakeApi({ 'POST groups': () => new Response('Write access denied', { status: 400 }) });
  openPage('/settings/group');
  renderScreen(<GroupPage />);
  const actor = userEvent.setup();
  await actor.type(await screen.findByLabelText('Name'), 'East');
  await actor.click(screen.getByRole('button', { name: 'Save' }));
  await waitFor(() =>
    expect(useMessagesStore.getState().messages[0]?.message).toBe('Write access denied'),
  );
  expect(visited).toEqual([]);
});

test('attributes are edited in the unit of the user and stored in the unit of the API', async () => {
  let current: Attributes = { speedLimit: 50, custom: true };
  function Host() {
    const [attributes, setAttributes] = useState(current);
    current = attributes;
    return (
      <EditAttributesAccordion
        attributes={attributes}
        setAttributes={setAttributes}
        definitions={{ speedLimit: { name: 'Speed Limit', type: 'number', dataType: 'speed' } }}
        focusAttribute="speedLimit"
      />
    );
  }
  renderScreen(<Host />, { user: { attributes: { language: 'en', speedUnit: 'kmh' } } });
  const actor = userEvent.setup();
  const field = await screen.findByLabelText<HTMLInputElement>('Speed Limit (km/h)');
  expect(field.value).toBe('92.6');
  await actor.clear(field);
  await actor.type(field, '185.2');
  expect(current.speedLimit).toBeCloseTo(100);
  await actor.click(screen.getByLabelText('custom'));
  expect(current.custom).toBe(false);

  await actor.click(screen.getByRole('button', { name: 'Add' }));
  await actor.click(within(screen.getByRole('dialog')).getAllByRole('combobox')[0]!);
  await actor.type(screen.getByPlaceholderText('Search'), 'myKey');
  await actor.click(screen.getByText(/“myKey”/));
  await actor.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Add' }));
  expect(current.myKey).toBe('');
});

test('links are saved one by one', async () => {
  const done = () => new Response(null, { status: 204 });
  const calls = fakeApi({
    'GET geofences?deviceId=5': [{ id: 1, name: 'Depot' }],
    'GET geofences': [
      { id: 1, name: 'Depot' },
      { id: 2, name: 'Port' },
    ],
    'POST permissions': done,
    'DELETE permissions': done,
  });
  renderScreen(
    <LinkField
      label="Geofences"
      endpointAll="geofences"
      endpointLinked="geofences?deviceId=5"
      baseId={5}
      keyBase="deviceId"
      keyLink="geofenceId"
    />,
  );
  const actor = userEvent.setup();
  await actor.click(await screen.findByRole('combobox', { name: 'Geofences' }));
  await actor.click(await screen.findByRole('option', { name: 'Port' }));
  await actor.click(screen.getByRole('option', { name: 'Depot' }));
  await waitFor(() => expect(calls).toHaveLength(4));
  expect(calls.slice(2).map(({ method, body }) => [method, body])).toEqual([
    ['POST', { deviceId: 5, geofenceId: 2 }],
    ['DELETE', { deviceId: 5, geofenceId: 1 }],
  ]);
});
