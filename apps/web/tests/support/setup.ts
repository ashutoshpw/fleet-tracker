import { afterEach, mock } from 'bun:test';
import { GlobalRegistrator } from '@happy-dom/global-registrator';
import type { ReactNode } from 'react';

/** Where the integration tests find the app, which passes /api on to a real server. */
export const appUrl = process.env.FLEET_WEB_URL ?? 'http://localhost:3100';

const { WebSocket } = globalThis;
GlobalRegistrator.register({ url: `${appUrl}/` });
globalThis.WebSocket = WebSocket;
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });

const setURL = (url: string) =>
  (window as unknown as { happyDOM: { setURL: (url: string) => void } }).happyDOM.setURL(url);

// Next's router needs a running Next app. This one keeps the address in happy-dom's window.
const listeners = new Set<() => void>();
let params: Record<string, string> = {};
export const visited: string[] = [];

export const openPage = (path: string, routeParams: Record<string, string> = {}) => {
  params = routeParams;
  setURL(new URL(path, appUrl).href);
  listeners.forEach((listener) => listener());
};
const go = (path: string) => {
  visited.push(path);
  openPage(path);
};
window.history.replaceState = (_data, _title, url) => {
  setURL(new URL(String(url), window.location.href).href);
  listeners.forEach((listener) => listener());
};
const router = { push: go, replace: go, back: () => visited.push('back') };

const { useSyncExternalStore, createElement } = await import('react');
const useLocation = <T>(read: () => T): T =>
  useSyncExternalStore((listener) => {
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  }, read);

void mock.module('next/navigation', () => ({
  useRouter: () => router,
  usePathname: () => useLocation(() => window.location.pathname),
  useSearchParams: () => new URLSearchParams(useLocation(() => window.location.search)),
  useParams: () => params,
}));
void mock.module('next/link', () => ({
  default: ({ children, href, ...props }: { children: ReactNode; href: string }) =>
    createElement('a', { ...props, href }, children),
}));

// happy-dom has no layout, so these say "wide screen" and "nothing scrolled into view".
window.matchMedia = ((query: string) => ({
  matches: query.includes('min-width'),
  media: query,
  addEventListener: () => undefined,
  removeEventListener: () => undefined,
})) as unknown as typeof window.matchMedia;
Element.prototype.scrollIntoView = () => undefined;
Element.prototype.hasPointerCapture = () => false;

const { cleanup } = await import('@testing-library/react');
const { clearSession, messagesActions, useMessagesStore, useSessionStore } =
  await import('../../store');

afterEach(() => {
  cleanup();
  clearSession();
  useSessionStore.setState({ server: null });
  useMessagesStore.getState().messages.forEach(({ key }) => messagesActions.remove(key));
  window.localStorage.clear();
  window.sessionStorage.clear();
  visited.length = 0;
});
