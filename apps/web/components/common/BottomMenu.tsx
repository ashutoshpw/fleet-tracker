// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import type { ReactNode } from 'react';
import { usePathname } from 'next/navigation';
import { FileTextIcon, LogOutIcon, MapIcon, SettingsIcon, UserIcon } from 'lucide-react';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { api } from '@/lib/api';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { nativePostMessage } from '@/lib/native-interface';
import { useNavigate } from '@/lib/navigation';
import { useRestriction } from '@/lib/permissions';
import type { User } from '@/lib/types';
import { cn } from '@/lib/utils';
import { useDevicesStore, useSessionStore, useUser } from '@/store';

/** Stops notifications to this phone, when the page runs inside a phone app. */
const removeNotificationToken = async (user: User): Promise<void> => {
  const token = window.localStorage.getItem('notificationToken');
  if (!token || user.readonly) {
    return;
  }
  window.localStorage.removeItem('notificationToken');
  const tokens = user.attributes.notificationTokens?.split(',') ?? [];
  if (tokens.includes(token)) {
    const remaining = tokens.filter((it) => it !== token).join(',');
    const attributes = { ...user.attributes, notificationTokens: remaining || undefined };
    await api.update('users', { ...user, attributes });
  }
};

export const useLogout = () => {
  const user = useUser();
  return useCatch(async () => {
    await removeNotificationToken(user);
    await api.session.logout();
    nativePostMessage('logout');
    // Loads the page anew on purpose, which leaves nothing of this user in memory.
    // eslint-disable-next-line @next/next/no-location-assign-relative-destination
    window.location.assign('/login');
  });
};

const itemClass =
  'flex h-full flex-1 flex-col items-center justify-center gap-0.5 rounded-md text-xs text-muted-foreground outline-none hover:text-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50';

interface ItemProps {
  label: string;
  icon: ReactNode;
  selected?: boolean;
  onClick: () => void;
}

const Item = ({ label, icon, selected, onClick }: ItemProps) => (
  <button
    type="button"
    aria-current={selected ? 'page' : undefined}
    className={cn(itemClass, selected && 'font-medium text-primary hover:text-primary')}
    onClick={onClick}
  >
    {icon}
    <span className="max-w-full truncate px-1">{label}</span>
  </button>
);

/** Map, reports, settings and account. At the bottom on phones, below the device list on desktop. */
export function BottomMenu() {
  const navigate = useNavigate();
  const pathname = usePathname();
  const t = useTranslation();
  const logout = useLogout();

  const readonly = useRestriction('readonly');
  const disableReports = useRestriction('disableReports');
  const user = useUser();
  const socket = useSessionStore((state) => state.socket);
  const accountPath = `/settings/user/${user.id}`;

  const openReports = () => {
    const { items, selectedId } = useDevicesStore.getState();
    const ids = Object.keys(items);
    const id = selectedId ?? (ids.length === 1 ? ids[0] : undefined);
    navigate(id === undefined ? '/reports/combined' : `/reports/combined?deviceId=${id}`);
  };

  return (
    <nav className="flex h-14 shrink-0 items-stretch gap-1 border-t bg-card px-2 py-1 print:hidden">
      <Item
        label={t('mapTitle')}
        selected={pathname === '/'}
        onClick={() => navigate('/')}
        icon={
          <span className="relative">
            <MapIcon className="size-5" />
            {socket === false && (
              <span
                role="img"
                aria-label={t('fleetOffline')}
                title={t('fleetOffline')}
                className="absolute -end-0.5 -top-0.5 size-2 rounded-full bg-destructive ring-2 ring-card"
              />
            )}
          </span>
        }
      />
      {!disableReports && (
        <Item
          label={t('reportTitle')}
          selected={pathname.startsWith('/reports')}
          onClick={openReports}
          icon={<FileTextIcon className="size-5" />}
        />
      )}
      {!readonly && (
        <Item
          label={t('settingsTitle')}
          selected={pathname.startsWith('/settings') && pathname !== accountPath}
          onClick={() => navigate('/settings/preferences?menu=true')}
          icon={<SettingsIcon className="size-5" />}
        />
      )}
      {readonly ? (
        <Item label={t('loginLogout')} onClick={logout} icon={<LogOutIcon className="size-5" />} />
      ) : (
        <DropdownMenu>
          <DropdownMenuTrigger
            className={cn(itemClass, pathname === accountPath && 'font-medium text-primary')}
          >
            <UserIcon className="size-5" />
            <span className="max-w-full truncate px-1">{t('settingsUser')}</span>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" side="top">
            <DropdownMenuItem onSelect={() => navigate(accountPath)}>
              <UserIcon />
              {t('settingsUser')}
            </DropdownMenuItem>
            <DropdownMenuItem variant="destructive" onSelect={logout}>
              <LogOutIcon />
              {t('loginLogout')}
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      )}
    </nav>
  );
}
