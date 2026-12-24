// Background location task. Imported from index.ts so the task is defined
// before the app registers, also when Android starts the app headless.
import * as Battery from 'expo-battery';
import * as Location from 'expo-location';
import * as TaskManager from 'expo-task-manager';
import { PermissionsAndroid, Platform } from 'react-native';

import { describeOutcome, normalizeServerUrl, type Fix } from '../protocol/osmand';
import { flushOnce, MAX_QUEUED_FIXES } from '../queue/queue';
import { sqliteQueue } from '../queue/sqliteQueue';
import type { AccuracyLevel, Settings } from '../settings/settings';
import { loadSettings } from '../settings/store';
import { shouldRecord } from './filter';
import { getStatus, updateStatus } from './status';

export const LOCATION_TASK = 'fleet-location-updates';

const ACCURACY: Record<AccuracyLevel, Location.Accuracy> = {
  high: Location.Accuracy.High,
  balanced: Location.Accuracy.Balanced,
  low: Location.Accuracy.Low,
};

async function readBattery(): Promise<{ battery: number | null; charging: boolean | null }> {
  try {
    const [level, state] = await Promise.all([
      Battery.getBatteryLevelAsync(),
      Battery.getBatteryStateAsync(),
    ]);
    return {
      battery: level >= 0 ? level * 100 : null,
      charging:
        state === Battery.BatteryState.UNKNOWN
          ? null
          : state === Battery.BatteryState.CHARGING || state === Battery.BatteryState.FULL,
    };
  } catch {
    return { battery: null, charging: null };
  }
}

function toFix(
  location: Location.LocationObject,
  power: { battery: number | null; charging: boolean | null },
): Fix {
  const c = location.coords;
  return {
    latitude: c.latitude,
    longitude: c.longitude,
    timestamp: location.timestamp,
    speed: c.speed,
    bearing: c.heading,
    altitude: c.altitude,
    accuracy: c.accuracy,
    battery: power.battery,
    charging: power.charging,
  };
}

/** Sends whatever is queued and records the result in the status. */
export async function syncNow(settings?: Settings): Promise<void> {
  const s = settings ?? (await loadSettings());
  const serverUrl = normalizeServerUrl(s.serverUrl);
  if (!serverUrl) return;
  const { outcome } = await flushOnce(sqliteQueue, {
    serverUrl,
    deviceId: s.deviceId,
    fetch: (url, init) => fetch(url, init),
  });
  if (!outcome) return;
  await updateStatus({
    lastSendAt: Date.now(),
    lastResult: describeOutcome(outcome),
    lastResultOk: outcome.kind === 'ok',
  });
}

async function handleLocations(locations: Location.LocationObject[]): Promise<void> {
  const settings = await loadSettings();
  const power = await readBattery();
  const status = await getStatus();
  let lastRecordedAt = status.lastRecordedAt;
  const sorted = [...locations].sort((a, b) => a.timestamp - b.timestamp);
  for (const location of sorted) {
    const fix = toFix(location, power);
    if (!shouldRecord(lastRecordedAt, fix, settings.intervalSeconds)) continue;
    await sqliteQueue.push(fix);
    lastRecordedAt = fix.timestamp;
  }
  await sqliteQueue.trim(MAX_QUEUED_FIXES);
  await updateStatus({
    lastFixAt: sorted[sorted.length - 1]?.timestamp ?? status.lastFixAt,
    lastRecordedAt,
  });
  await syncNow(settings);
}

TaskManager.defineTask<{ locations: Location.LocationObject[] }>(
  LOCATION_TASK,
  async ({ data, error }) => {
    if (error) {
      await updateStatus({ lastResult: `Location error: ${error.message}`, lastResultOk: false });
      return;
    }
    if (data?.locations?.length) await handleLocations(data.locations);
  },
);

export async function isTracking(): Promise<boolean> {
  try {
    return await Location.hasStartedLocationUpdatesAsync(LOCATION_TASK);
  } catch {
    return false;
  }
}

/** Asks for permissions and starts updates. Returns a message to show, or null on success. */
export async function startTracking(settings: Settings): Promise<string | null> {
  const foreground = await Location.requestForegroundPermissionsAsync();
  if (!foreground.granted) return 'Location permission is needed to track this phone.';

  if (Platform.OS === 'android' && Number(Platform.Version) >= 33) {
    // Without it Android hides the tracking notification; tracking still works.
    await PermissionsAndroid.request(PermissionsAndroid.PERMISSIONS.POST_NOTIFICATIONS);
  }

  // Optional on Android with a foreground service, but it keeps tracking steadier.
  // On Android 11+ this opens the system settings page ("Allow all the time").
  const background = await Location.getBackgroundPermissionsAsync();
  if (!background.granted && background.canAskAgain) {
    await Location.requestBackgroundPermissionsAsync();
  }

  if (await isTracking()) await Location.stopLocationUpdatesAsync(LOCATION_TASK);

  await Location.startLocationUpdatesAsync(LOCATION_TASK, {
    accuracy: ACCURACY[settings.accuracy],
    timeInterval: settings.intervalSeconds * 1000,
    distanceInterval: settings.distanceMeters,
    showsBackgroundLocationIndicator: true,
    pausesUpdatesAutomatically: false,
    activityType: Location.ActivityType.AutomotiveNavigation,
    foregroundService: {
      notificationTitle: 'Fleet is tracking your location',
      notificationBody: `Reporting every ${settings.intervalSeconds} s`,
      notificationColor: '#1F6FEB',
      killServiceOnDestroy: false,
    },
  });
  return null;
}

export async function stopTracking(): Promise<void> {
  if (await isTracking()) await Location.stopLocationUpdatesAsync(LOCATION_TASK);
}
