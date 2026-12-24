// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import {
  useCallback,
  useEffect,
  useEffectEvent,
  useRef,
  useState,
  useSyncExternalStore,
  type DependencyList,
} from 'react';
import { reportError } from '@/store/messages';

export const pageSize = 50;

type Cleanup = () => void;

/**
 * Runs an async function when `deps` change and reports what it throws to the user. `signal` is
 * aborted when the component goes away or the function runs again. A returned function is called
 * at the same moment.
 */
export const useAsyncTask = (
  task: (options: { signal: AbortSignal }) => Promise<Cleanup | null | undefined | void>,
  deps: DependencyList,
): void => {
  useEffect(() => {
    const controller = new AbortController();
    let cleanup: Cleanup | null | undefined | void;
    task({ signal: controller.signal })
      .then((result) => {
        if (controller.signal.aborted) {
          result?.();
        } else {
          cleanup = result;
        }
      })
      .catch((error: unknown) => {
        if (!controller.signal.aborted) {
          reportError(error);
        }
      });
    return () => {
      controller.abort();
      cleanup?.();
    };
    // The caller lists the dependencies. ESLint checks them at the call.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);
};

/** Wraps an async event handler, so that a failure is shown to the user. */
export const useCatch =
  <A extends unknown[]>(method: (...args: A) => Promise<unknown>) =>
  (...args: A): void => {
    method(...args).catch(reportError);
  };

/** `useCatch` with a stable identity, for effects and memoized children. */
export const useCatchCallback = <A extends unknown[]>(
  method: (...args: A) => Promise<unknown>,
  deps: DependencyList,
): ((...args: A) => void) =>
  useCallback(
    (...args: A) => {
      method(...args).catch(reportError);
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps, react-hooks/use-memo
    deps,
  );

/** Returns a ref for the last row of a list. Loads the next page when that row becomes visible. */
export const useScrollToLoad = (loadMore: () => Promise<unknown>) => {
  const [sentinel, setSentinel] = useState<Element | null>(null);
  const loading = useRef(false);

  const onVisible = useEffectEvent(() => {
    if (!loading.current) {
      loading.current = true;
      loadMore()
        .catch(reportError)
        .finally(() => {
          loading.current = false;
        });
    }
  });

  useEffect(() => {
    if (!sentinel) {
      return undefined;
    }
    const observer = new IntersectionObserver(([entry]) => {
      if (entry?.isIntersecting) {
        onVisible();
      }
    });
    observer.observe(sentinel);
    return () => observer.disconnect();
  }, [sentinel]);

  return setSentinel;
};

export const useMediaQuery = (query: string): boolean =>
  useSyncExternalStore(
    useCallback(
      (listener: () => void) => {
        const media = window.matchMedia(query);
        media.addEventListener('change', listener);
        return () => media.removeEventListener('change', listener);
      },
      [query],
    ),
    () => window.matchMedia(query).matches,
    () => false,
  );

/** Wide enough for a side menu next to the content. The same width as Tailwind's `md`. */
export const useDesktop = (): boolean => useMediaQuery('(min-width: 48rem)');

/** Too narrow for rows of icon buttons. Below Tailwind's `sm`. */
export const usePhone = (): boolean => useMediaQuery('(max-width: 39.99rem)');
