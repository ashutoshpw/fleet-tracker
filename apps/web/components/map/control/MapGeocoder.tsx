// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { createPortal } from 'react-dom';
import type { Feature, FeatureCollection } from 'geojson';
import { SearchIcon } from 'lucide-react';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Skeleton } from '@/components/ui/skeleton';
import { useAsyncTask } from '@/lib/hooks';
import { useLocalization } from '@/lib/i18n/provider';
import { controlPosition, getMap } from '../core/map';
import { toMapCoordinates } from '../core/map-util';
import { useMapControl } from './useMapControl';

const typingPause = 300;
const noResults: Feature[] = [];

/** Resolves after a while, or fails when the search has been given up. */
const pause = (duration: number, signal: AbortSignal): Promise<void> =>
  new Promise((resolve, reject) => {
    const timer = setTimeout(resolve, duration);
    signal.addEventListener('abort', () => {
      clearTimeout(timer);
      reject(new DOMException('Aborted', 'AbortError'));
    });
  });

const searchPlaces = async (query: string, signal: AbortSignal): Promise<Feature[]> => {
  const params = new URLSearchParams({ q: query, format: 'geojson', addressdetails: '1' });
  const response = await fetch(`https://nominatim.openstreetmap.org/search?${params}`, { signal });
  if (!response.ok) {
    throw new Error(`Nominatim: HTTP ${response.status}`);
  }
  return ((await response.json()) as FeatureCollection).features ?? noResults;
};

const showPlace = ({ bbox }: Feature) => {
  if (bbox) {
    const [west, south, east, north] = bbox as [number, number, number, number];
    getMap().fitBounds([toMapCoordinates(west, south), toMapCoordinates(east, north)], {
      padding: 40,
    });
  }
};

function PlaceSearch({ onSelect }: { onSelect: (place: Feature) => void }) {
  const { t } = useLocalization();
  const [input, setInput] = useState('');
  const [found, setFound] = useState({ query: '', places: noResults });
  const query = input.trim();
  const loading = query !== found.query;

  useAsyncTask(
    async ({ signal }) => {
      if (!query) {
        setFound({ query, places: noResults });
        return;
      }
      await pause(typingPause, signal);
      let places = noResults;
      try {
        places = await searchPlaces(query, signal);
      } finally {
        if (!signal.aborted) {
          setFound({ query, places });
        }
      }
    },
    [query],
  );

  return (
    <>
      <div className="p-2">
        <Input
          type="search"
          autoFocus
          aria-label={t('sharedSearch')}
          placeholder={t('sharedSearch')}
          value={input}
          onChange={(event) => setInput(event.target.value)}
        />
      </div>
      {query && loading && (
        <div className="flex flex-col gap-3 border-t p-3" role="status">
          <Skeleton className="h-4" />
          <Skeleton className="h-4 w-4/5" />
          <Skeleton className="h-4 w-2/3" />
        </div>
      )}
      {query && !loading && (
        <ul className="max-h-80 overflow-y-auto border-t p-1">
          {found.places.map((place) => (
            <li key={String(place.properties?.place_id)}>
              <button
                type="button"
                className="w-full rounded-sm px-2 py-2.5 text-start text-sm outline-none hover:bg-accent focus-visible:bg-accent"
                onClick={() => onSelect(place)}
              >
                {String(place.properties?.display_name)}
              </button>
            </li>
          ))}
          {!found.places.length && (
            <li className="p-3 text-center text-sm text-muted-foreground">{t('sharedNoData')}</li>
          )}
        </ul>
      )}
    </>
  );
}

/** The map button that searches for an address with OpenStreetMap's Nominatim. */
export function MapGeocoder() {
  const { t, direction } = useLocalization();
  const container = useMapControl(controlPosition('top', 'end', direction));
  const [open, setOpen] = useState(false);

  return createPortal(
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger
        aria-label={t('sharedSearch')}
        title={t('sharedSearch')}
        className="fleet-map-button"
      >
        <SearchIcon className="size-4.5" />
      </PopoverTrigger>
      <PopoverContent align="end" className="w-80 max-w-[calc(100vw-1rem)] p-0">
        <PlaceSearch
          onSelect={(place) => {
            showPlace(place);
            setOpen(false);
          }}
        />
      </PopoverContent>
    </Popover>,
    container,
  );
}
