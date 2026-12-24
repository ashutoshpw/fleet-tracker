// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useMemo, useState } from 'react';
import {
  DownloadIcon,
  FastForwardIcon,
  PauseIcon,
  PlayIcon,
  RewindIcon,
  SlidersHorizontalIcon,
} from 'lucide-react';
import { BackHeader } from '@/components/common/BackHeader';
import { IconButton } from '@/components/common/IconButton';
import { StatusCard } from '@/components/common/StatusCard';
import { MapView } from '@/components/map/core/MapView';
import { MapCamera } from '@/components/map/MapCamera';
import { MapGeofence } from '@/components/map/MapGeofence';
import { MapPadding } from '@/components/map/MapPadding';
import { MapPositionMarkers } from '@/components/map/MapPositionMarkers';
import { MapRoutePath } from '@/components/map/MapRoutePath';
import { MapRoutePoints } from '@/components/map/MapRoutePoints';
import { MapScale } from '@/components/map/MapScale';
import { MapOverlay } from '@/components/map/overlay/MapOverlay';
import { ReportFilter } from '@/components/reports/ReportFilter';
import { Slider } from '@/components/ui/slider';
import { api, apiUrl } from '@/lib/api';
import { useCatchCallback, useDesktop } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useQueryParams } from '@/lib/navigation';
import type { Position } from '@/lib/types';
import { formatTime } from '@/lib/util/formatter';
import { cn } from '@/lib/utils';
import { useDevicesStore } from '@/store';

const noPositions: Position[] = [];
/** Milliseconds between two positions while playing. */
const stepInterval = 500;
/** Width of the panel and the gap around it, as in the classes below. */
const panelOffset = 372;

interface PlayerProps {
  positions: readonly Position[];
  index: number;
  setIndex: (update: (index: number) => number) => void;
}

/** Moves through the positions by hand, or one after the other. */
function Player({ positions, index, setIndex }: PlayerProps) {
  const t = useTranslation();
  const last = positions.length - 1;
  const position = positions[index];
  const deviceName = useDevicesStore((state) => position && state.items[position.deviceId]?.name);
  const [started, setStarted] = useState(false);
  const playing = started && index < last;

  useEffect(() => {
    if (!playing) {
      return undefined;
    }
    const timer = setInterval(() => setIndex((previous) => previous + 1), stepInterval);
    return () => clearInterval(timer);
  }, [playing, setIndex]);

  return (
    <div className="flex flex-col gap-3 p-4">
      <p className="truncate text-center font-medium">{deviceName}</p>
      <Slider
        aria-label={t('reportReplay')}
        max={last}
        value={[index]}
        onValueChange={([value = 0]) => setIndex(() => value)}
        className="h-6"
      />
      <div className="grid grid-cols-[1fr_auto_1fr] items-center gap-2 text-xs text-muted-foreground tabular-nums">
        <span>{`${index + 1}/${positions.length}`}</span>
        <div className="flex">
          <IconButton
            label={t('fleetPreviousPosition')}
            size="icon"
            className="text-foreground"
            disabled={playing || index <= 0}
            onClick={() => setIndex((previous) => previous - 1)}
          >
            <RewindIcon className="rtl:rotate-180" />
          </IconButton>
          <IconButton
            label={t(playing ? 'fleetPause' : 'fleetPlay')}
            size="icon"
            className="text-foreground"
            disabled={index >= last}
            onClick={() => setStarted(!playing)}
          >
            {playing ? <PauseIcon /> : <PlayIcon className="rtl:rotate-180" />}
          </IconButton>
          <IconButton
            label={t('fleetNextPosition')}
            size="icon"
            className="text-foreground"
            disabled={playing || index >= last}
            onClick={() => setIndex((previous) => previous + 1)}
          >
            <FastForwardIcon className="rtl:rotate-180" />
          </IconButton>
        </div>
        <span className="text-end">{formatTime(position?.fixTime, 'seconds')}</span>
      </div>
    </div>
  );
}

/** Plays back where a device has been. */
export default function ReplayPage() {
  const t = useTranslation();
  const desktop = useDesktop();
  const [params] = useQueryParams();
  const from = params.get('from');
  const to = params.get('to');

  const [loaded, setLoaded] = useState(noPositions);
  const [loading, setLoading] = useState(false);
  const [index, setIndex] = useState(0);
  const [filterOpen, setFilterOpen] = useState(false);
  const [showCard, setShowCard] = useState(false);

  // Choosing another device takes the period out of the address. The old route goes with it.
  const positions = from && to ? loaded : noPositions;
  const position = positions[index];
  const current = useMemo(() => (position ? [position] : []), [position]);
  const ready = !loading && positions.length > 0;
  const playerShown = ready && !filterOpen;
  const startOffset = desktop ? panelOffset : 0;

  const onShow = useCatchCallback(
    async (query: { deviceIds: number[]; from: string; to: string }) => {
      const [deviceId] = query.deviceIds;
      setLoading(true);
      try {
        const result = await api.positions({ deviceId, from: query.from, to: query.to });
        setIndex(0);
        setLoaded(result);
        if (!result.length) {
          throw new Error(t('sharedNoData'));
        }
        setFilterOpen(false);
      } finally {
        setLoading(false);
      }
    },
    [t],
  );

  return (
    <div className="relative h-full overflow-hidden">
      <div className="absolute inset-0 isolate">
        <MapView>
          <MapPadding start={startOffset} />
          <MapOverlay />
          <MapGeofence />
          <MapRoutePath positions={positions} />
          <MapRoutePoints
            positions={positions}
            onClick={(_, clicked) => setIndex(clicked)}
            showSpeedControl
          />
          <MapPositionMarkers
            positions={current}
            onMarkerClick={() => setShowCard(true)}
            titleField="fixTime"
          />
          <MapScale />
          <MapCamera positions={positions} />
        </MapView>
      </div>
      <div className="absolute inset-x-0 top-0 z-10 overflow-hidden border-b bg-card shadow-md md:inset-x-auto md:start-3 md:top-3 md:w-90 md:rounded-lg md:border">
        <BackHeader title={t('reportReplay')}>
          {ready && (
            <>
              <IconButton label={t('fleetDownloadRoute')} asChild>
                <a
                  href={apiUrl('positions/kml', { deviceId: positions[0]?.deviceId, from, to })}
                  download
                >
                  <DownloadIcon />
                </a>
              </IconButton>
              <IconButton
                label={t('fleetFilter')}
                aria-expanded={filterOpen}
                onClick={() => setFilterOpen(!filterOpen)}
              >
                <SlidersHorizontalIcon />
              </IconButton>
            </>
          )}
        </BackHeader>
        {playerShown && <Player positions={positions} index={index} setIndex={setIndex} />}
        {/* It stays there while it is hidden, because it is what loads the route of the address. */}
        <div className={cn('*:border-b-0', playerShown && 'hidden')}>
          <ReportFilter deviceType="single" onShow={onShow} loading={loading} />
        </div>
      </div>
      {showCard && position && (
        <StatusCard
          deviceId={position.deviceId}
          position={position}
          onClose={() => setShowCard(false)}
          disableActions
          startOffset={startOffset}
        />
      )}
    </div>
  );
}
