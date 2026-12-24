// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import dayjs from 'dayjs';
import { api } from './api';

/** The bridge that Traccar's phone apps (Manager) add to the page. The names are their contract. */
interface NativeBridge {
  postMessage: (message: string) => void;
}

export interface NativeNotification {
  data: { eventId?: string };
  notification: { body: string };
}

declare global {
  interface Window {
    appInterface?: NativeBridge;
    webkit?: { messageHandlers?: { appInterface?: NativeBridge } };
    handleLoginToken?: (token: string) => void;
    updateNotificationToken?: (token: string) => void;
    handleNativeNotification?: (message: NativeNotification) => void;
  }
}

const getBridge = (): NativeBridge | undefined =>
  typeof window === 'undefined'
    ? undefined
    : (window.webkit?.messageHandlers?.appInterface ?? window.appInterface);

export const isNativeEnvironment = (): boolean => Boolean(getBridge());

export const nativePostMessage = (message: string): void => getBridge()?.postMessage(message);

/** Gives the phone app a token, so that it can sign in again on its own. */
export const generateLoginToken = async (): Promise<void> => {
  if (isNativeEnvironment()) {
    const token = await api.session.token(dayjs().add(6, 'month').toDate()).catch(() => '');
    nativePostMessage(`login|${token}`);
  }
};

const createChannel = <T>() => {
  const listeners = new Set<(value: T) => void>();
  return {
    emit: (value: T) => listeners.forEach((listener) => listener(value)),
    subscribe: (listener: (value: T) => void) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
};

export const loginTokenChannel = createChannel<string>();
export const notificationTokenChannel = createChannel<string>();
export const nativeNotificationChannel = createChannel<NativeNotification>();

if (typeof window !== 'undefined') {
  window.handleLoginToken = loginTokenChannel.emit;
  window.updateNotificationToken = notificationTokenChannel.emit;
  window.handleNativeNotification = nativeNotificationChannel.emit;
}
