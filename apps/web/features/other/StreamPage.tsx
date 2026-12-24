// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useRef, useState } from 'react';
import { useSearchParams } from 'next/navigation';
import { PlayIcon, SquareIcon } from 'lucide-react';
import { BackHeader } from '@/components/common/BackHeader';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { api, apiUrl } from '@/lib/api';
import { useCatchCallback } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useDevicesStore } from '@/store';

interface PlayerProps {
  deviceId: number;
  channel: number;
  onError: () => void;
}

/** Asks the device to send video, and to stop when the player goes away. */
function Player({ deviceId, channel, onError }: PlayerProps) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const onErrorRef = useRef(onError);
  useEffect(() => {
    onErrorRef.current = onError;
  });

  const sendCommand = useCatchCallback(
    async (type: 'videoStart' | 'videoStop') =>
      api.send('commands/send', {
        method: 'POST',
        json: { deviceId, type, attributes: { index: channel } },
      }),
    [deviceId, channel],
  );

  useEffect(() => {
    let active = true;
    let destroy: (() => void) | undefined;

    const start = async (video: HTMLVideoElement) => {
      // Loaded on demand, because it is large and few people need it.
      const { default: Hls, Events } = await import('hls.js');
      if (!active) {
        return;
      }
      const source = apiUrl(`stream/${deviceId}/${channel}/live.m3u8`);
      if (!Hls.isSupported()) {
        // Safari on iPhones plays these streams by itself.
        video.src = source;
        return;
      }
      const hls = new Hls();
      destroy = () => hls.destroy();
      hls.on(Events.MANIFEST_PARSED, () => {
        // Browsers may refuse to start on their own. The user can press play then.
        video.play().catch(() => undefined);
      });
      hls.on(Events.ERROR, (_, { fatal }) => {
        if (fatal) {
          onErrorRef.current();
        }
      });
      hls.loadSource(source);
      hls.attachMedia(video);
    };

    sendCommand('videoStart');
    if (videoRef.current) {
      start(videoRef.current).catch(() => onErrorRef.current());
    }
    return () => {
      active = false;
      destroy?.();
      sendCommand('videoStop');
    };
  }, [deviceId, channel, sendCommand]);

  return (
    <video
      ref={videoRef}
      className="max-h-full max-w-full"
      autoPlay
      muted
      playsInline
      controls
      onError={onError}
    />
  );
}

/** Live video of a camera at a device. A device can have several, called channels. */
export default function StreamPage() {
  const t = useTranslation();
  const deviceId = Number(useSearchParams().get('deviceId'));
  const deviceName = useDevicesStore((state) => state.items[deviceId]?.name);

  const [channel, setChannel] = useState(1);
  const [playing, setPlaying] = useState(false);
  const [failed, setFailed] = useState(false);

  return (
    <div className="flex h-full flex-col">
      <BackHeader title={deviceName ?? t('linkLiveVideo')}>
        <Label htmlFor="channel" className="max-sm:sr-only">
          {t('commandIndex')}
        </Label>
        <Input
          id="channel"
          type="number"
          min={1}
          className="w-16"
          value={channel}
          disabled={playing}
          onChange={(event) => setChannel(Number(event.target.value) || 1)}
        />
        <Button
          variant={playing ? 'destructive' : 'default'}
          disabled={!deviceId}
          onClick={() => {
            setFailed(false);
            setPlaying(!playing);
          }}
        >
          {playing ? <SquareIcon /> : <PlayIcon />}
          <span className="max-sm:sr-only">
            {t(playing ? 'commandVideoStop' : 'commandVideoStart')}
          </span>
        </Button>
      </BackHeader>
      <div className="flex min-h-0 flex-1 items-center justify-center bg-muted">
        {failed && <p role="alert">{t('errorConnection')}</p>}
        {playing && !failed && (
          <Player deviceId={deviceId} channel={channel} onError={() => setFailed(true)} />
        )}
      </div>
    </div>
  );
}
