// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useRef, useState, type PointerEvent as ReactPointerEvent, type ReactNode } from 'react';
import Link from 'next/link';
import {
  EllipsisIcon,
  PencilIcon,
  RouteIcon,
  SendIcon,
  Trash2Icon,
  XIcon,
  type LucideIcon,
} from 'lucide-react';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { usePositionAttributes } from '@/lib/attributes/usePositionAttributes';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import { useDeviceReadonly, useRestriction } from '@/lib/permissions';
import { useAttributePreference } from '@/lib/preferences';
import type { Position } from '@/lib/types';
import { mediaUrl } from '@/lib/util/media-url';
import { cn } from '@/lib/utils';
import { devicesActions, useDevicesStore, useServer, useUser } from '@/store';
import { IconButton } from './IconButton';
import { PositionValue } from './PositionValue';
import { RemoveDialog } from './RemoveDialog';

interface Offset {
  x: number;
  y: number;
}

const clamp = (value: number, min: number, max: number) => Math.min(Math.max(value, min), max);

/** Lets the user move a card by its header, as far as the edges of the window. */
const useDragging = () => {
  const cardRef = useRef<HTMLDivElement>(null);
  const [offset, setOffset] = useState<Offset>({ x: 0, y: 0 });

  const onPointerDown = (event: ReactPointerEvent<HTMLElement>) => {
    const card = cardRef.current?.getBoundingClientRect();
    if (!card || event.button !== 0 || (event.target as Element).closest('button')) {
      return;
    }
    event.preventDefault();
    const { clientX, clientY } = event;
    const onMove = (move: PointerEvent) => {
      const x = clamp(move.clientX - clientX, -card.left, window.innerWidth - card.right);
      const y = clamp(move.clientY - clientY, -card.top, window.innerHeight - card.bottom);
      setOffset({ x: offset.x + x, y: offset.y + y });
    };
    const onEnd = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onEnd);
      window.removeEventListener('pointercancel', onEnd);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onEnd);
    window.addEventListener('pointercancel', onEnd);
  };

  return { cardRef, offset, onPointerDown };
};

const ExternalItem = ({ href, children }: { href: string; children: ReactNode }) => (
  <DropdownMenuItem asChild>
    <a href={href} target="_blank" rel="noreferrer">
      {children}
    </a>
  </DropdownMenuItem>
);

/** What else can be done with a device or the place where it is. */
function ExtraMenu({ deviceId, position }: { deviceId: number; position: Position | undefined }) {
  const t = useTranslation();
  const navigate = useNavigate();
  const readonly = useRestriction('readonly');
  const shareDisabled = useServer().attributes.disableShare;
  const { temporary } = useUser();
  const navigationAppLink = useAttributePreference('navigationAppLink');
  const navigationAppTitle = useAttributePreference('navigationAppTitle');

  const createGeofence = useCatch(async ({ latitude, longitude }: Position) => {
    const { id } = await api.create('geofences', {
      name: t('sharedGeofence'),
      area: `CIRCLE (${latitude} ${longitude}, 50)`,
    });
    await api.permissions.add({ deviceId, geofenceId: id });
    navigate(`/settings/geofence/${id}`);
  });

  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          variant="ghost"
          size="icon"
          aria-label={t('sharedExtra')}
          title={t('sharedExtra')}
          disabled={!position}
        >
          <EllipsisIcon />
        </Button>
      </DropdownMenuTrigger>
      {position && (
        <DropdownMenuContent align="start" side="top">
          <DropdownMenuItem
            // The only protocol so far that can send live video.
            disabled={position.protocol !== 'jt808'}
            onSelect={() => navigate(`/stream?deviceId=${deviceId}`)}
          >
            {t('linkLiveVideo')}
          </DropdownMenuItem>
          {!readonly && (
            <DropdownMenuItem onSelect={() => createGeofence(position)}>
              {t('sharedCreateGeofence')}
            </DropdownMenuItem>
          )}
          <ExternalItem
            href={`https://www.google.com/maps/search/?api=1&query=${position.latitude}%2C${position.longitude}`}
          >
            {t('linkGoogleMaps')}
          </ExternalItem>
          <ExternalItem
            href={`https://maps.apple.com/?ll=${position.latitude},${position.longitude}`}
          >
            {t('linkAppleMaps')}
          </ExternalItem>
          <ExternalItem
            href={`https://www.google.com/maps/@?api=1&map_action=pano&viewpoint=${position.latitude}%2C${position.longitude}&heading=${position.course}`}
          >
            {t('linkStreetView')}
          </ExternalItem>
          {navigationAppTitle && navigationAppLink && (
            <ExternalItem
              href={navigationAppLink
                .replace('{latitude}', String(position.latitude))
                .replace('{longitude}', String(position.longitude))}
            >
              {navigationAppTitle}
            </ExternalItem>
          )}
          {!shareDisabled && !temporary && (
            <DropdownMenuItem onSelect={() => navigate(`/settings/device/${deviceId}/share`)}>
              {t('sharedShare')}
            </DropdownMenuItem>
          )}
        </DropdownMenuContent>
      )}
    </DropdownMenu>
  );
}

function PositionRows({ position }: { position: Position }) {
  const t = useTranslation();
  const definitions = usePositionAttributes(t);
  const items = useAttributePreference(
    'positionItems',
    'fixTime,address,speed,totalDistance',
  ).split(',');

  return (
    <div className="max-h-[40dvh] overflow-y-auto px-4 pb-2">
      <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-1.5 text-sm">
        {items.map((key) => {
          const isProperty = Object.hasOwn(position, key);
          if (!isProperty && !Object.hasOwn(position.attributes, key)) {
            return null;
          }
          return (
            <div key={key} className="contents">
              <dt className="max-w-28 text-muted-foreground">{definitions[key]?.name ?? key}</dt>
              <dd className="wrap-anywhere tabular-nums">
                <PositionValue
                  position={position}
                  {...(isProperty ? { property: key } : { attribute: key })}
                />
              </dd>
            </div>
          );
        })}
      </dl>
      <Link
        href={`/position/${position.id}`}
        className="mt-2 inline-block text-sm text-primary hover:underline"
      >
        {t('sharedShowDetails')}
      </Link>
    </div>
  );
}

interface Props {
  deviceId: number;
  position: Position | undefined;
  onClose: () => void;
  /** Leaves only the extra menu, for pages that show the past. */
  disableActions?: boolean;
  /** Pixels at the start side that a panel covers. The card is centred in what is left. */
  startOffset?: number;
}

/**
 * The latest values of a device over the lower part of the map. Its container must be positioned.
 */
export function StatusCard({
  deviceId,
  position,
  onClose,
  disableActions = false,
  startOffset = 0,
}: Props) {
  const t = useTranslation();
  const navigate = useNavigate();
  const deviceReadonly = useDeviceReadonly();
  const device = useDevicesStore((state) => state.items[deviceId]);
  const { cardRef, offset, onPointerDown } = useDragging();
  const [removing, setRemoving] = useState(false);

  const onRemoved = useCatch(async () => {
    devicesActions.refresh(await api.list('devices'));
    onClose();
  });

  if (!device) {
    return null;
  }

  const image = mediaUrl(device.uniqueId, device.attributes.deviceImage as string | undefined);

  const actions: { title: string; icon: LucideIcon; disabled: boolean; onClick: () => void }[] = [
    {
      title: t('reportReplay'),
      icon: RouteIcon,
      disabled: disableActions || !position,
      onClick: () => navigate(`/replay?deviceId=${deviceId}`),
    },
    {
      title: t('commandTitle'),
      icon: SendIcon,
      disabled: disableActions,
      onClick: () => navigate(`/settings/device/${deviceId}/command`),
    },
    {
      title: t('sharedEdit'),
      icon: PencilIcon,
      disabled: disableActions || deviceReadonly,
      onClick: () => navigate(`/settings/device/${deviceId}`),
    },
    {
      title: t('sharedRemove'),
      icon: Trash2Icon,
      disabled: disableActions || deviceReadonly,
      onClick: () => setRemoving(true),
    },
  ];

  return (
    <div
      className="pointer-events-none absolute end-0 bottom-6 z-20 flex justify-center px-3"
      style={{ insetInlineStart: startOffset }}
    >
      <section
        ref={cardRef}
        aria-label={device.name}
        className="pointer-events-auto flex w-76 max-w-full flex-col rounded-lg border bg-card text-card-foreground shadow-lg"
        style={{ transform: `translate(${offset.x}px, ${offset.y}px)` }}
      >
        <header
          className={cn(
            'flex cursor-move touch-none items-start gap-2 rounded-t-lg py-2 ps-4 pe-2 select-none',
            image && 'mb-2 h-36 border-b bg-cover bg-center',
          )}
          style={image ? { backgroundImage: `url("${image}")` } : undefined}
          onPointerDown={onPointerDown}
        >
          <h2 className="min-w-0 flex-1 py-1.5 leading-5 font-semibold">
            <span
              className={cn(
                'inline-block max-w-full truncate align-top',
                image && 'rounded-sm bg-card px-1.5',
              )}
            >
              {device.name}
            </span>
          </h2>
          <IconButton
            label={t('fleetClose')}
            variant={image ? 'outline' : 'ghost'}
            onClick={onClose}
          >
            <XIcon />
          </IconButton>
        </header>
        {position && <PositionRows position={position} />}
        <footer className="flex justify-between border-t px-2 py-1">
          <ExtraMenu deviceId={deviceId} position={position} />
          {actions.map(({ title, icon: Icon, disabled, onClick }) => (
            <IconButton
              key={title}
              label={title}
              size="icon"
              disabled={disabled}
              onClick={onClick}
              className={cn(Icon === Trash2Icon && 'text-destructive hover:text-destructive')}
            >
              <Icon />
            </IconButton>
          ))}
        </footer>
      </section>
      <RemoveDialog
        open={removing}
        endpoint="devices"
        itemId={deviceId}
        itemName={device.name}
        onResult={(removed) => {
          setRemoving(false);
          if (removed) {
            onRemoved();
          }
        }}
      />
    </div>
  );
}
