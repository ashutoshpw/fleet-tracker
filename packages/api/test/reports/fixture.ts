import type { Comparison } from './harness';

export const ADMIN = 'admin@fleet.test:admin';
export const USER = 'user@fleet.test:user';
export const RESTRICTED = 'restricted@fleet.test:restricted';

/** Numbers that look random and are the same in every run. */
function randomNumbers(seed: number): () => number {
  let state = seed;
  return () => {
    state = (Math.imul(state, 1_103_515_245) + 12_345) & 0x7fffffff;
    return state / 0x7fffffff;
  };
}

interface DeviceRow {
  id: number;
  name: string;
  groupId: number | null;
  attributes?: string;
  lastUpdate?: string;
  phone?: string;
  model?: string;
  contact?: string;
  status?: string;
}

/** Attributes are JSON text here, so that 5 and 5.0 stay different in both databases. */
const DEVICES: DeviceRow[] = [
  { id: 1, name: 'Car', groupId: 1, lastUpdate: '2025-12-30T12:00:00Z', phone: '+100', model: 'M & "1"', contact: 'Zoë <z>', status: 'online' },
  { id: 2, name: "'Van/2 [north]: a very long name here'", groupId: 2, attributes: '{"report.trip.useIgnition":true,"fuelCapacity":60}' },
  { id: 3, name: 'Car', groupId: null, attributes: '{"report.ignoreOdometer":"true","report.trip.minDistance":1500,"report.trip.minDuration":"60","report.trip.stopGap":600,"report.trip.minimalTripDistance":2500,"report.trip.minimalTripDuration":900}' },
  { id: 4, name: 'Quiet', groupId: 3 },
  { id: 5, name: 'Hidden', groupId: null },
];

const FIRST_DAYS = ['2025-12-26', '2025-12-28', '2025-12-31', '2026-03-08', '2026-03-29'];

/** Drives, traffic lights, parking, lost signal, and fields that only some positions have. */
function* drive(device: number, day: string, firstId: number) {
  const random = randomNumbers(device * 1000 + Number(day.replaceAll('-', '')));
  let id = firstId;
  let time = Date.parse(`${day}T00:03:00Z`) + device * 7000;
  let latitude = 28.5 + device / 10;
  let longitude = -0.2 + device / 7;
  let totalDistance = device * 1000.5;
  let odometer = 40_000 + device;
  let hours = 3_600_000 * device;
  let fuel = 80;
  const end = Date.parse(`${day}T23:50:00Z`);
  while (time < end) {
    const moving = random() < 0.5;
    const steps = 2 + Math.floor(random() * (moving ? 14 : 9));
    for (let step = 0; step < steps && time < end; step += 1) {
      const gap = random() < 0.03 ? 5400 : random() < 0.1 ? 700 : 30 + Math.floor(random() * 90);
      time += gap * 1000 + (random() < 0.2 ? 250 : 0);
      const speed = moving ? Math.round(random() * 6000) / 100 : random() < 0.2 ? 0.3 : 0;
      const distance = moving ? speed * 0.514444 * Math.min(gap, 200) : random() * 8;
      latitude += (distance / 111_320) * (random() < 0.8 ? 0.7 : -0.7);
      longitude += (distance / 111_320) * 0.7;
      totalDistance += distance;
      odometer += Math.round(distance);
      hours += moving ? gap * 1000 : 0;
      fuel -= moving ? 0.37 : 0;
      if (fuel < 10) fuel = 80;
      const attributes = [
        `"motion":${moving}`, `"distance":${distance.toFixed(2)}`, `"totalDistance":${totalDistance.toFixed(2)}`,
        ...(device !== 3 || random() < 0.7 ? [`"ignition":${moving || random() < 0.1}`] : []),
        ...(device === 1 ? [`"odometer":${odometer}`, `"hours":${hours}`, `"fuel":${fuel.toFixed(1)}`] : []),
        ...(device === 2 ? [`"fuelLevel":${Math.round(fuel)}`, `"hours":${hours}`] : []),
        ...(device === 3 ? [`"fuelUsed":${(totalDistance / 9000).toFixed(3)}`, `"odometer":${odometer}`] : []),
        ...(random() < 0.3 ? [`"driverUniqueId":"${random() < 0.6 ? 'D1' : 'D9'}"`] : []),
        ...(random() < 0.05 ? ['"business":true', '"note":"a, {b} \\"c\\"","list":[1,2.0]'] : []),
      ];
      yield {
        id, deviceid: device, protocol: 'osmand', servertime: time + 900, devicetime: time, fixtime: time,
        valid: random() > 0.05, latitude: Number(latitude.toFixed(6)), longitude: Number(longitude.toFixed(6)),
        altitude: Math.round(random() * 3000) / 10, speed, course: Math.floor(random() * 360),
        address: random() < 0.25 ? `${id} Main St, "Zoë" & Co` : null, accuracy: random() < 0.3 ? 5.5 : 0,
        attributes: `{${attributes.join(',')}}`,
      };
      id += 1;
    }
  }
}

export async function seed(comparison: Comparison): Promise<void> {
  const post = async (path: string, as: string | null, json: object) => {
    const { stock, fleet } = await comparison.request(path, as ?? ':', 'standard', {
      method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(json),
    });
    for (const [side, answer] of Object.entries({ stock, fleet })) {
      if (answer.status !== 200) throw new Error(`${side} ${path}: ${answer.status} ${new TextDecoder().decode(answer.body)}`);
    }
  };
  await comparison.sql('UPDATE tc_servers SET registration = true');
  await post('/users', null, { name: 'Admin', email: 'admin@fleet.test', password: 'admin' });
  await post('/users', ADMIN, { name: 'User', email: 'user@fleet.test', password: 'user' });
  await post('/users', ADMIN, { name: 'Restricted', email: 'restricted@fleet.test', password: 'restricted', disableReports: true });

  const { sql } = { sql: comparison.sql.bind(comparison) };
  await sql(`INSERT INTO tc_groups (id, name, groupid, attributes) VALUES
    (1, 'Cars', NULL, '{"report.trip.minimalParkingDuration":120}'), (2, 'Vans & more', 1, '{"report.trip.minimalNoDataDuration":600}'),
    (3, 'Empty', 1, '{}')`);
  for (const device of DEVICES) {
    await sql(`INSERT INTO tc_devices (id, name, uniqueid, groupid, attributes, lastupdate, phone, model, contact, status)
      VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)`, [
      device.id, device.name, `unit${device.id}`, device.groupId, device.attributes ?? '{}', device.lastUpdate ?? null,
      device.phone ?? null, device.model ?? null, device.contact ?? null, device.status ?? null]);
  }
  await sql(`INSERT INTO tc_drivers (id, name, uniqueid, attributes) VALUES (1, 'Dana', 'D1', '{}')`);
  await sql(`INSERT INTO tc_geofences (id, name, description, area, attributes) VALUES
    (1, 'Depot', '', 'CIRCLE (28.6 0 , 500)', '{}'), (2, 'Secret', '', 'CIRCLE (28.6 0, 500)', '{}'), (3, 'Yard', '', 'CIRCLE (28.6 0, 50)', '{}')`);
  await sql(`INSERT INTO tc_maintenances (id, name, type, start, period, attributes) VALUES
    (1, 'Oil', 'totalDistance', 1, 1, '{}'), (2, 'Unseen', 'totalDistance', 1, 1, '{}')`);
  await sql('INSERT INTO tc_user_group (userid, groupid) VALUES (2, 1)');
  await sql('INSERT INTO tc_user_device (userid, deviceid) VALUES (2, 3), (1, 1), (1, 2), (1, 3), (1, 4), (1, 5), (3, 1)');
  await sql('INSERT INTO tc_user_geofence (userid, geofenceid) VALUES (2, 1), (2, 3), (1, 1), (1, 2)');
  await sql('INSERT INTO tc_user_maintenance (userid, maintenanceid) VALUES (2, 1), (1, 1), (1, 2)');

  let id = 1;
  let eventId = 1;
  for (const device of [1, 2, 3, 5]) {
    const random = randomNumbers(device);
    for (const day of FIRST_DAYS) {
      const positions = [...drive(device, day, id)];
      id += positions.length;
      const columns = Object.keys(positions[0]!).join(', ');
      const date = (value: number) => new Date(value).toISOString();
      for (const position of positions) {
        await sql(`INSERT INTO tc_positions (${columns}) VALUES (${Object.keys(position).map((_, i) => `$${i + 1}`).join(', ')})`,
          Object.entries(position).map(([key, value]) => (key.endsWith('time') ? date(value as number) : value)));
      }
      const event = (type: string, time: number, position: number | null, attributes = '{}', geofence: number | null = null,
        maintenance: number | null = null) => sql(`INSERT INTO tc_events (id, type, eventtime, deviceid, positionid, geofenceid,
          maintenanceid, attributes) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)`,
      [eventId++, type, date(time), device, position, geofence, maintenance, attributes]);

      let motion = positions[0]!.attributes.includes('"motion":true');
      for (const position of positions) {
        const time = position.fixtime;
        const now = position.attributes.includes('"motion":true');
        if (now !== motion && random() < 0.6) {
          motion = now;
          await event(now ? 'deviceMoving' : 'deviceStopped', time, position.id);
        }
        const roll = random();
        if (roll < 0.02) await event('alarm', time + 1, position.id, `{"alarm":"${random() < 0.5 ? 'sos' : 'lowBattery'}"}`);
        else if (roll < 0.05) await event('geofenceEnter', time + 1, position.id, '{}', 1 + Math.floor(random() * 3));
        else if (roll < 0.08) await event('geofenceExit', time + 1, position.id, '{}', 1 + Math.floor(random() * 3));
        else if (roll < 0.09) await event('maintenance', time + 1, position.id, '{"totalDistance":5.0}', null, 1 + Math.floor(random() * 2));
        else if (roll < 0.1) await event('deviceOnline', time + 1, null);
        else if (roll < 0.11) await event('deviceFuelDrop', time + 1, position.id, '{"before":50.0,"after":42.5}');
        else if (roll < 0.12) await event('deviceFuelIncrease', time + 1, position.id, '{"before":20,"after":70.25}');
      }
      await event('deviceMoving', positions[0]!.fixtime + 2, 999_999);
    }
  }
  // Traccar reads the latest position from tc_devices; Fleet also needs its time, which a trigger fills in.
  await sql('UPDATE tc_devices SET positionid = (SELECT max(id) FROM tc_positions WHERE deviceid = tc_devices.id)');
}
