// Persists settings in SQLite. The device ID is generated once and then kept.
import { kvGet, kvSet } from '../storage/db';
import { generateDeviceId, parseSettings, type Settings } from './settings';

const KEY = 'settings';

export async function loadSettings(): Promise<Settings> {
  const raw = await kvGet<unknown>(KEY);
  const storedId = await kvGet<string>('generatedDeviceId');
  const deviceId = storedId ?? generateDeviceId();
  if (!storedId) await kvSet('generatedDeviceId', deviceId);
  const settings = parseSettings(raw, deviceId);
  if (!raw) await kvSet(KEY, settings);
  return settings;
}

export async function saveSettings(settings: Settings): Promise<void> {
  await kvSet(KEY, settings);
}
