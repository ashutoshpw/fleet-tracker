// Fills a Traccar or Fleet server with demo devices that have driven a round today.
//   node scripts/seed-demo.mjs [server] [device port address]
// Signs in as FLEET_DEMO_EMAIL / FLEET_DEMO_PASSWORD. Running it again adds nothing twice.
const server = process.argv[2] ?? 'http://localhost:8082';
const tracker = process.argv[3] ?? 'http://localhost:5055';
const email = process.env.FLEET_DEMO_EMAIL ?? 'admin@fleet.test';
const password = process.env.FLEET_DEMO_PASSWORD ?? 'admin';

let cookie = '';
const call = async (path, options = {}) => {
  const response = await fetch(`${server}/api/${path}`, {
    ...options,
    headers: { cookie, 'content-type': 'application/json', ...options.headers },
  });
  if (!response.ok) {
    throw new Error(`${path}: ${response.status} ${await response.text()}`);
  }
  cookie = response.headers.get('set-cookie')?.split(';')[0] ?? cookie;
  return response.json();
};
const post = (path, body) => call(path, { method: 'POST', body: JSON.stringify(body) });

const ensure = async (path, key, item) => {
  const existing = (await call(path)).find((it) => it[key] === item[key]);
  return { item: existing ?? (await post(path, { attributes: {}, ...item })), created: !existing };
};

await call('session', {
  method: 'POST',
  headers: { 'content-type': 'application/x-www-form-urlencoded' },
  body: new URLSearchParams({ email, password }),
});

const { item: group } = await ensure('groups', 'name', { name: 'Demo vans' });
await ensure('geofences', 'name', {
  name: 'Demo depot',
  area: 'CIRCLE (28.6139 77.2090, 600)',
});

const devices = [
  { uniqueId: 'demo-van-1', name: 'Van 1', category: 'van', latitude: 28.6139, longitude: 77.209 },
  {
    uniqueId: 'demo-truck-2',
    name: 'Truck 2',
    category: 'truck',
    latitude: 28.5355,
    longitude: 77.391,
  },
  {
    uniqueId: 'demo-bike-3',
    name: 'Bike 3',
    category: 'motorcycle',
    latitude: 28.4595,
    longitude: 77.0266,
  },
];

const minute = 60_000;
const start = Date.now() - 70 * minute;

for (const [index, { latitude, longitude, ...device }] of devices.entries()) {
  const { created } = await ensure('devices', 'uniqueId', { ...device, groupId: group.id });
  if (!created) {
    continue;
  }
  // 40 minutes on a circle at about 40 km/h, then parked until now.
  for (let step = 0; step <= 60; step += 1) {
    const driving = step >= 10 && step <= 50;
    const angle = (Math.max(0, Math.min(step, 50) - 10) / 40) * 2 * Math.PI;
    const query = new URLSearchParams({
      id: device.uniqueId,
      timestamp: String(Math.round((start + step * minute) / 1000)),
      lat: (latitude + 0.036 * Math.sin(angle)).toFixed(6),
      lon: (longitude + 0.041 * (Math.cos(angle) - 1)).toFixed(6),
      speed: driving ? String(20 + 6 * Math.sin(step + index)) : '0',
      bearing: String(Math.round((360 - (angle * 180) / Math.PI) % 360)),
      batt: String(95 - step / 4),
    });
    const response = await fetch(`${tracker}/?${query}`);
    if (!response.ok) {
      throw new Error(`Position was refused: ${response.status}`);
    }
  }
}
console.log(`Ready: ${devices.length} devices, 1 group, 1 geofence`);
