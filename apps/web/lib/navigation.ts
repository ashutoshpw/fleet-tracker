import { useCallback, useMemo } from 'react';
import { useParams, useRouter, useSearchParams } from 'next/navigation';

/** Goes to a path, or back with -1. The function never changes, so effects can depend on it. */
export const useNavigate = () => {
  const router = useRouter();
  return useCallback(
    (target: string | -1, options?: { replace?: boolean }) => {
      if (target === -1) {
        router.back();
      } else if (options?.replace) {
        router.replace(target);
      } else {
        router.push(target);
      }
    },
    [router],
  );
};

/** The `[id]` of the current route, or undefined on a page for a new item. */
export const useItemId = (): string | undefined => {
  const { id } = useParams<{ id?: string }>();
  return id;
};

/**
 * The query string and a function that replaces it. Only the address changes. Nothing is loaded
 * from the server and no history entry is added.
 */
export const useQueryParams = (): [URLSearchParams, (params: URLSearchParams) => void] => {
  const search = useSearchParams().toString();
  const params = useMemo(() => new URLSearchParams(search), [search]);
  const setParams = useCallback((next: URLSearchParams) => {
    const query = next.toString();
    window.history.replaceState(null, '', `${window.location.pathname}${query && `?${query}`}`);
  }, []);
  return [params, setParams];
};
