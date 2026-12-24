// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useEffectEvent, useState } from 'react';
import { createPortal } from 'react-dom';
import { LayersIcon, SlidersHorizontalIcon } from 'lucide-react';
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useLocalization } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import { usePersistedState } from '@/lib/use-persisted-state';
import { controlPosition, getMap } from '../core/map';
import type { MapStyle } from '../core/useMapStyles';
import { useMapControl } from './useMapControl';

const noLayers: string[] = [];

const titleOf = (metadata: unknown): string | undefined =>
  (metadata as Record<string, string> | undefined)?.['fleet:title'];

const collectTitles = (): string[] => [
  ...new Set((getMap().getStyle()?.layers ?? []).flatMap((layer) => titleOf(layer.metadata) ?? [])),
];

const applyVisibility = (hidden: readonly string[]): void => {
  const map = getMap();
  map.getStyle()?.layers.forEach((layer) => {
    const title = titleOf(layer.metadata);
    if (title) {
      const visibility = hidden.includes(title) ? 'none' : 'visible';
      if ((map.getLayoutProperty(layer.id, 'visibility') ?? 'visible') !== visibility) {
        map.setLayoutProperty(layer.id, 'visibility', visibility);
      }
    }
  });
};

interface Props {
  styles: readonly MapStyle[];
  selectedId: string | undefined;
  onSelect: (id: string) => void;
}

/** The map button that changes the base map and hides layers. */
export function MapSwitcher({ styles, selectedId, onSelect }: Props) {
  const { t, direction } = useLocalization();
  const navigate = useNavigate();
  const container = useMapControl(controlPosition('top', 'end', direction));
  const [hidden, setHidden] = usePersistedState('hiddenMapLayers', noLayers);
  const [titles, setTitles] = useState(noLayers);

  const update = useEffectEvent(() => {
    const next = collectTitles();
    setTitles((previous) => (previous.join('\n') === next.join('\n') ? previous : next));
    applyVisibility(hidden);
  });

  useEffect(() => {
    const map = getMap();
    const onStyleData = () => update();
    map.on('styledata', onStyleData);
    return () => {
      map.off('styledata', onStyleData);
    };
  }, []);

  useEffect(() => applyVisibility(hidden), [hidden]);

  const toggleLayer = (title: string) =>
    setHidden((previous) =>
      previous.includes(title) ? previous.filter((it) => it !== title) : [...previous, title],
    );

  return createPortal(
    <DropdownMenu>
      <DropdownMenuTrigger
        aria-label={t('fleetMapLayers')}
        title={t('fleetMapLayers')}
        className="fleet-map-button"
      >
        <LayersIcon className="size-4.5" />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        {styles.map((style) => (
          <DropdownMenuCheckboxItem
            key={style.id}
            checked={style.id === selectedId}
            onSelect={() => onSelect(style.id)}
          >
            {style.title}
          </DropdownMenuCheckboxItem>
        ))}
        {titles.length > 0 && <DropdownMenuSeparator />}
        {titles.map((title) => (
          <DropdownMenuCheckboxItem
            key={title}
            checked={!hidden.includes(title)}
            onSelect={(event) => {
              // Keeps the menu open, because several layers are often changed at once.
              event.preventDefault();
              toggleLayer(title);
            }}
          >
            {title}
          </DropdownMenuCheckboxItem>
        ))}
        <DropdownMenuSeparator />
        <DropdownMenuItem onSelect={() => navigate('/settings/preferences')}>
          <SlidersHorizontalIcon />
          {t('sharedPreferences')}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>,
    container,
  );
}
