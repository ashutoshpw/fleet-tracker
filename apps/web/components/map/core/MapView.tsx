// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import 'maplibre-gl/dist/maplibre-gl.css';
import {
  Component,
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useMemo,
  useRef,
  type ReactNode,
} from 'react';
import { AttributionControl, NavigationControl } from 'maplibre-gl';
import { useDarkMode } from '@/components/app/ThemeController';
import { useLocalization, useTranslation } from '@/lib/i18n/provider';
import { useAttributePreference, usePreference } from '@/lib/preferences';
import { usePersistedState } from '@/lib/use-persisted-state';
import { reportError } from '@/store';
import { MapSwitcher } from '../control/MapSwitcher';
import { controlPosition, getMap, getMapElement, useMapReady, useMapStore } from './map';
import { addMapImages } from './map-images';
import { useMapStyles, type MapStyle } from './useMapStyles';

const defaultStyles = 'openFreeMap,openFreeMapDark';

/** The styles to offer, and the one to show. */
const useSelectedStyle = () => {
  const allStyles = useMapStyles();
  const dark = useDarkMode();
  const active = useAttributePreference('activeMapStyles', defaultStyles);
  const preferred = usePreference('map') ?? (dark ? 'openFreeMapDark' : 'openFreeMap');
  const [chosen, setChosen] = usePersistedState<string | null>('selectedMapStyle', null);

  const styles = useMemo(() => {
    const ids = active.split(',');
    const offered = allStyles.filter((style) => style.available && ids.includes(style.id));
    return offered.length ? offered : allStyles.filter((style) => style.id === 'openFreeMap');
  }, [allStyles, active]);

  const selected =
    styles.find((style) => style.id === chosen) ??
    styles.find((style) => style.id === preferred) ??
    styles[0];
  return { styles, selected, setChosen };
};

const useMapStyleLoader = (style: MapStyle | undefined) => {
  const loadStyle = useEffectEvent((next: MapStyle) => {
    const map = getMap();
    map.setTransformRequest(next.transformRequest ?? null);
    map.setStyle(next.style, { diff: false });
  });
  // `useMapStyles` makes new objects when a key changes, but the map only has to start over when
  // the address of the style does.
  const identity = style && JSON.stringify([style.id, style.style]);

  useEffect(() => {
    if (!style) {
      return undefined;
    }
    const map = getMap();
    let active = true;
    useMapStore.setState({ ready: false, coordinateSystem: style.coordinateSystem ?? null });
    const onLoad = () => {
      addMapImages(map)
        .catch(reportError)
        .finally(() => {
          if (active) {
            useMapStore.setState({ ready: true });
          }
        });
    };
    map.once('style.load', onLoad);
    loadStyle(style);
    return () => {
      active = false;
      map.off('style.load', onLoad);
      useMapStore.setState({ ready: false });
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [identity]);
};

function MapSurface({ children }: { children?: ReactNode }) {
  const containerRef = useRef<HTMLDivElement>(null);
  const ready = useMapReady();
  const { direction } = useLocalization();
  const { styles, selected, setChosen } = useSelectedStyle();
  const maxZoom = useAttributePreference<number>('web.maxZoom');

  useMapStyleLoader(selected);

  useEffect(() => {
    const map = getMap();
    const attribution = new AttributionControl({ compact: true });
    const navigation = new NavigationControl();
    map.addControl(attribution, controlPosition('bottom', 'end', direction));
    map.addControl(navigation, controlPosition('top', 'end', direction));
    return () => {
      map.removeControl(navigation);
      map.removeControl(attribution);
    };
  }, [direction]);

  useEffect(() => {
    if (maxZoom) {
      getMap().setMaxZoom(Number(maxZoom));
    }
  }, [maxZoom]);

  useLayoutEffect(() => {
    const container = containerRef.current;
    const element = getMapElement();
    container?.appendChild(element);
    getMap().resize();
    return () => {
      container?.removeChild(element);
    };
  }, []);

  return (
    <div ref={containerRef} className="size-full">
      <MapSwitcher styles={styles} selectedId={selected?.id} onSelect={setChosen} />
      {ready && children}
    </div>
  );
}

function MapUnavailable({ message }: { message: string }) {
  const t = useTranslation();
  return (
    <div
      role="alert"
      className="grid size-full place-content-center gap-1 bg-muted p-6 text-center"
    >
      <p className="font-medium">{t('fleetSomethingWrong')}</p>
      <p className="max-w-md text-muted-foreground">{message}</p>
    </div>
  );
}

/** A browser without WebGL cannot draw the map. The rest of the page still works then. */
class MapErrorBoundary extends Component<{ children: ReactNode }, { message: string | null }> {
  override state = { message: null };

  static getDerivedStateFromError(error: unknown) {
    return { message: error instanceof Error ? error.message : String(error) };
  }

  override render() {
    return this.state.message === null ? (
      this.props.children
    ) : (
      <MapUnavailable message={this.state.message} />
    );
  }
}

/**
 * The map, filling its container. Children are map layers and controls. They are rendered once the
 * base map has loaded, and again from the start when another base map is chosen.
 */
export function MapView({ children }: { children?: ReactNode }) {
  return (
    <MapErrorBoundary>
      <MapSurface>{children}</MapSurface>
    </MapErrorBoundary>
  );
}
