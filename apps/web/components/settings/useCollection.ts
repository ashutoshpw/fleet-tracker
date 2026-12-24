// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useCallback, useReducer, useState } from 'react';
import { api, type ResourceName, type Resources } from '@/lib/api';
import { pageSize, useAsyncTask, useScrollToLoad } from '@/lib/hooks';

/** Changes the list as well as the keyword does, for example `all=true` for administrators. */
type Filters = Record<string, string | number | boolean | undefined>;

/**
 * The rows of a list page: loads 50 at a time while the user scrolls, and starts over when the
 * keyword or a filter changes. Put `sentinelRef` on the row below the last one.
 */
export const useCollection = <K extends ResourceName>(name: K, filters: Filters = {}) => {
  const [items, setItems] = useState<Resources[K][]>([]);
  const [hasMore, setHasMore] = useState(true);
  const [loading, setLoading] = useState(true);
  const [keyword, setKeyword] = useState('');
  const [reloadKey, reload] = useReducer((count: number) => count + 1, 0);
  const filterKey = JSON.stringify(filters);

  const load = useCallback(
    async (offset: number, signal?: AbortSignal) => {
      const query = {
        ...(JSON.parse(filterKey) as Filters),
        limit: pageSize,
        offset,
        keyword: keyword || undefined,
      };
      const page = await api.list(name, query, signal);
      if (!signal?.aborted) {
        setItems((previous) => (offset ? [...previous, ...page] : page));
        setHasMore(page.length >= pageSize);
      }
    },
    [name, keyword, filterKey],
  );

  useAsyncTask(
    async ({ signal }) => {
      void reloadKey;
      // The old rows stay until the new ones are here, so that an open menu or question stays too.
      setLoading(true);
      await load(0, signal);
      if (!signal.aborted) {
        setLoading(false);
      }
    },
    [load, reloadKey],
  );

  const sentinel = useScrollToLoad(() => load(items.length));

  return {
    items,
    hasMore,
    keyword,
    setKeyword,
    reload,
    /** Null until the first page is there, so that it is not asked for twice. */
    sentinelRef: items.length > 0 && !loading ? sentinel : null,
  };
};
