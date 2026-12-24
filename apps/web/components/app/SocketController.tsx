// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useRef } from 'react';
import { api, ApiError } from '@/lib/api';
import { useAsyncTask } from '@/lib/hooks';
import { LiveSocket, type SocketTarget } from '@/lib/live-socket';
import {
  nativeNotificationChannel,
  nativePostMessage,
  type NativeNotification,
} from '@/lib/native-interface';
import { getFeatures } from '@/lib/permissions';
import { selectAttributePreference } from '@/lib/preferences';
import type { FleetEvent, SocketMessage } from '@/lib/types';
import {
  clearSession,
  devicesActions,
  eventsActions,
  longMessageMs,
  messagesActions,
  reportError,
  sessionActions,
  useSessionStore,
} from '@/store';
import { UpdateThrottle } from '@/store/throttle';

const tokenLifetime = 60 * 60 * 1000;
const renewTokenAfter = 50 * 60 * 1000;

/**
 * Where live updates come from. With `NEXT_PUBLIC_FLEET_SOCKET_URL` the socket is on another host,
 * which does not get this host's cookie, so the address carries a short-lived token.
 */
const resolveTarget = async (): Promise<SocketTarget> => {
  const socketUrl = process.env.NEXT_PUBLIC_FLEET_SOCKET_URL;
  if (socketUrl) {
    const url = new URL(socketUrl);
    url.searchParams.set('token', await api.session.token(new Date(Date.now() + tokenLifetime)));
    return { url: url.href, renewAfter: renewTokenAfter };
  }
  const url = new URL('/api/socket', window.location.href);
  url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:';
  return { url: url.href };
};

let alarmAudio: HTMLAudioElement | undefined;
const playAlarm = () => {
  alarmAudio ??= new Audio('/sounds/alarm.mp3');
  alarmAudio.currentTime = 0;
  // Browsers refuse sound until the user has touched the page. That is not worth an error.
  alarmAudio.play().catch(() => undefined);
};

/** Both settings are lists separated by commas, of event types and of alarm types. */
export const isSoundEvent = (event: FleetEvent, soundEvents: string, soundAlarms: string) =>
  soundEvents.split(',').includes(event.type) ||
  (event.type === 'alarm' && soundAlarms.split(',').includes(String(event.attributes.alarm)));

/** Lists new events, plays a sound and shows messages, as the user's settings say. */
const handleEvents = (events: FleetEvent[]): void => {
  const state = useSessionStore.getState();
  if (!getFeatures(state.server, state.user).disableEvents) {
    eventsActions.add(events);
  }
  const soundEvents = String(selectAttributePreference('soundEvents')(state) ?? '');
  const soundAlarms = String(selectAttributePreference('soundAlarms')(state) ?? 'sos');
  if (events.some((event) => isSoundEvent(event, soundEvents, soundAlarms))) {
    playAlarm();
  }
  events.forEach(({ attributes: { message } }) => {
    if (message) {
      messagesActions.push({
        message: String(message),
        severity: 'info',
        duration: longMessageMs,
      });
    }
  });
};

/** A phone app passes on the push notifications that arrive while the page is open. */
const handleNativeNotification = async (message: NativeNotification): Promise<void> => {
  if (message.data.eventId) {
    const event = await api.event(message.data.eventId);
    const attributes = { ...event.attributes, message: message.notification.body };
    handleEvents([{ ...event, attributes }]);
  }
};

/** Keeps devices, positions and events up to date while somebody is signed in. */
export function SocketController() {
  const includeLogs = useSessionStore((state) => state.includeLogs);
  const socketRef = useRef<LiveSocket | null>(null);

  useAsyncTask(async ({ signal }) => {
    devicesActions.refresh(await api.list('devices', undefined, signal));
    if (signal.aborted) {
      return undefined;
    }
    nativePostMessage('authenticated');

    const throttle = new UpdateThrottle({
      updateDevices: devicesActions.update,
      updatePositions: sessionActions.updatePositions,
    });
    throttle.start();

    const onMessage = ({ devices, positions, events, logs }: SocketMessage) => {
      if (devices) {
        throttle.updateDevices(devices);
      }
      if (positions) {
        throttle.updatePositions(positions);
      }
      if (events) {
        handleEvents(events);
      }
      if (logs) {
        sessionActions.updateLogs(logs);
      }
    };

    /** While there is no socket, the state is read once per attempt. */
    const loadState = async () => {
      try {
        const [devices, positions] = await Promise.all([
          api.list('devices', undefined, signal),
          api.positions(undefined, signal),
        ]);
        devicesActions.update(devices);
        sessionActions.updatePositions(positions);
      } catch (error) {
        if (error instanceof ApiError && error.status === 401) {
          // The session has ended. The app then asks to sign in again.
          clearSession();
        }
      }
    };

    const socket = new LiveSocket({
      resolveTarget,
      onOpen: () => sessionActions.updateSocket(true),
      onLost: () => {
        sessionActions.updateSocket(false);
        void loadState();
      },
      onMessage,
    });
    socketRef.current = socket;
    socket.setIncludeLogs(useSessionStore.getState().includeLogs);
    socket.connect();

    return () => {
      socketRef.current = null;
      socket.stop();
      throttle.stop();
    };
  }, []);

  useEffect(() => socketRef.current?.setIncludeLogs(includeLogs), [includeLogs]);

  useEffect(() => {
    const check = () => socketRef.current?.check();
    const onVisibility = () => {
      if (!document.hidden) {
        check();
      }
    };
    window.addEventListener('online', check);
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      window.removeEventListener('online', check);
      document.removeEventListener('visibilitychange', onVisibility);
    };
  }, []);

  useEffect(
    () =>
      nativeNotificationChannel.subscribe((message) => {
        handleNativeNotification(message).catch(reportError);
      }),
    [],
  );

  return null;
}
