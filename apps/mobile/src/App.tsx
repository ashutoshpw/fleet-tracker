import { StatusBar } from 'expo-status-bar';
import { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Pressable,
  ScrollView,
  StyleSheet,
  Text,
  TextInput,
  View,
} from 'react-native';

import { normalizeServerUrl } from './protocol/osmand';
import { sqliteQueue } from './queue/sqliteQueue';
import { parseSettings, validateSettings, type AccuracyLevel, type Settings } from './settings/settings';
import { loadSettings, saveSettings } from './settings/store';
import { getStatus, type Status } from './tracking/status';
import { isTracking, startTracking, stopTracking, syncNow } from './tracking/task';

const ACCURACY_OPTIONS: AccuracyLevel[] = ['high', 'balanced', 'low'];
const REFRESH_MS = 2_000;
const RETRY_MS = 30_000;

interface Form {
  serverUrl: string;
  deviceId: string;
  intervalSeconds: string;
  distanceMeters: string;
  accuracy: AccuracyLevel;
}

const toForm = (s: Settings): Form => ({
  serverUrl: s.serverUrl,
  deviceId: s.deviceId,
  intervalSeconds: String(s.intervalSeconds),
  distanceMeters: String(s.distanceMeters),
  accuracy: s.accuracy,
});

const formatTime = (ms: number | null): string =>
  ms === null ? 'never' : new Date(ms).toLocaleTimeString();

export default function App() {
  const [form, setForm] = useState<Form | null>(null);
  const [tracking, setTracking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<Status | null>(null);
  const [queued, setQueued] = useState(0);

  const refresh = useCallback(async () => {
    const [s, n, t] = await Promise.all([getStatus(), sqliteQueue.count(), isTracking()]);
    setStatus(s);
    setQueued(n);
    setTracking(t);
  }, []);

  useEffect(() => {
    loadSettings()
      .then((s) => {
        setForm(toForm(s));
        return refresh();
      })
      .catch((error: unknown) => Alert.alert('Fleet', String(error)));
    const poll = setInterval(refresh, REFRESH_MS);
    // While the screen is open, retry queued points even when no new fix arrives.
    const retry = setInterval(() => {
      syncNow().catch(() => undefined);
    }, RETRY_MS);
    return () => {
      clearInterval(poll);
      clearInterval(retry);
    };
  }, [refresh]);

  const update = <K extends keyof Form>(key: K, value: Form[K]) =>
    setForm((f) => (f ? { ...f, [key]: value } : f));

  /** Validates and saves the form; returns the saved settings or null. */
  const save = async (): Promise<Settings | null> => {
    if (!form) return null;
    const settings = parseSettings(
      {
        ...form,
        serverUrl: normalizeServerUrl(form.serverUrl) ?? '',
        intervalSeconds: Number(form.intervalSeconds),
        distanceMeters: Number(form.distanceMeters),
      },
      form.deviceId,
    );
    const problems = validateSettings(settings);
    if (form.serverUrl.trim() && !settings.serverUrl) problems.unshift('The server URL is not valid.');
    if (problems.length) {
      Alert.alert('Check settings', problems.join('\n'));
      return null;
    }
    await saveSettings(settings);
    setForm(toForm(settings));
    return settings;
  };

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    try {
      await action();
    } catch (error) {
      Alert.alert('Fleet', error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
      refresh();
    }
  };

  const onSave = () =>
    run(async () => {
      const settings = await save();
      // Apply new interval or accuracy straight away.
      if (settings && tracking) {
        const message = await startTracking(settings);
        if (message) Alert.alert('Fleet', message);
      }
    });

  const onToggle = () =>
    run(async () => {
      if (tracking) {
        await stopTracking();
        return;
      }
      const settings = await save();
      if (!settings) return;
      const message = await startTracking(settings);
      if (message) Alert.alert('Fleet', message);
    });

  if (!form) {
    return (
      <View style={styles.screen}>
        <Text style={styles.muted}>Loading…</Text>
      </View>
    );
  }

  return (
    <View style={styles.screen}>
      <StatusBar style="dark" />
      <ScrollView contentContainerStyle={styles.content} keyboardShouldPersistTaps="handled">
        <Text style={styles.title}>Fleet</Text>

        <View style={styles.card}>
          <Text style={styles.statusLine}>
            {tracking ? 'Tracking is on' : 'Tracking is off'}
          </Text>
          <Text style={styles.muted}>Last fix: {formatTime(status?.lastFixAt ?? null)}</Text>
          <Text style={styles.muted}>
            Last send: {formatTime(status?.lastSendAt ?? null)}
            {status?.lastResult ? ` · ${status.lastResult}` : ''}
          </Text>
          <Text style={status?.lastResultOk === false ? styles.error : styles.muted}>
            Queued points: {queued}
          </Text>
        </View>

        <Pressable
          accessibilityRole="button"
          disabled={busy}
          onPress={onToggle}
          style={[styles.button, tracking ? styles.stop : styles.start, busy && styles.disabled]}
        >
          <Text style={styles.buttonText}>{tracking ? 'Stop tracking' : 'Start tracking'}</Text>
        </Pressable>

        <Text style={styles.label}>Server URL</Text>
        <TextInput
          style={styles.input}
          value={form.serverUrl}
          onChangeText={(v) => update('serverUrl', v)}
          placeholder="https://your-server.example.com/"
          autoCapitalize="none"
          autoCorrect={false}
          keyboardType="url"
        />

        <Text style={styles.label}>Device ID</Text>
        <TextInput
          style={styles.input}
          value={form.deviceId}
          onChangeText={(v) => update('deviceId', v)}
          autoCapitalize="none"
          autoCorrect={false}
        />

        <View style={styles.row}>
          <View style={styles.half}>
            <Text style={styles.label}>Interval (seconds)</Text>
            <TextInput
              style={styles.input}
              value={form.intervalSeconds}
              onChangeText={(v) => update('intervalSeconds', v)}
              keyboardType="number-pad"
            />
          </View>
          <View style={styles.half}>
            <Text style={styles.label}>Distance (metres)</Text>
            <TextInput
              style={styles.input}
              value={form.distanceMeters}
              onChangeText={(v) => update('distanceMeters', v)}
              keyboardType="number-pad"
            />
          </View>
        </View>

        <Text style={styles.label}>Accuracy</Text>
        <View style={styles.row}>
          {ACCURACY_OPTIONS.map((option) => (
            <Pressable
              key={option}
              accessibilityRole="radio"
              accessibilityState={{ selected: form.accuracy === option }}
              onPress={() => update('accuracy', option)}
              style={[styles.chip, form.accuracy === option && styles.chipOn]}
            >
              <Text style={form.accuracy === option ? styles.chipTextOn : styles.chipText}>
                {option}
              </Text>
            </Pressable>
          ))}
        </View>

        <Pressable
          accessibilityRole="button"
          disabled={busy}
          onPress={onSave}
          style={[styles.button, styles.secondary, busy && styles.disabled]}
        >
          <Text style={styles.secondaryText}>Save settings</Text>
        </Pressable>
      </ScrollView>
    </View>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1, backgroundColor: '#fff' },
  content: { padding: 20, paddingTop: 48, gap: 8 },
  title: { fontSize: 28, fontWeight: '700', marginBottom: 8 },
  card: { borderWidth: 1, borderColor: '#ddd', borderRadius: 8, padding: 12, gap: 4 },
  statusLine: { fontSize: 16, fontWeight: '600' },
  muted: { color: '#555' },
  error: { color: '#b42318' },
  label: { marginTop: 8, fontWeight: '600' },
  input: {
    borderWidth: 1,
    borderColor: '#ccc',
    borderRadius: 6,
    paddingHorizontal: 10,
    paddingVertical: 8,
    fontSize: 16,
  },
  row: { flexDirection: 'row', gap: 8 },
  half: { flex: 1 },
  chip: { borderWidth: 1, borderColor: '#ccc', borderRadius: 16, paddingHorizontal: 14, paddingVertical: 6 },
  chipOn: { backgroundColor: '#1F6FEB', borderColor: '#1F6FEB' },
  chipText: { color: '#333' },
  chipTextOn: { color: '#fff' },
  button: { marginTop: 12, borderRadius: 8, paddingVertical: 14, alignItems: 'center' },
  start: { backgroundColor: '#1F6FEB' },
  stop: { backgroundColor: '#b42318' },
  secondary: { borderWidth: 1, borderColor: '#1F6FEB' },
  disabled: { opacity: 0.5 },
  buttonText: { color: '#fff', fontSize: 16, fontWeight: '600' },
  secondaryText: { color: '#1F6FEB', fontSize: 16, fontWeight: '600' },
});
