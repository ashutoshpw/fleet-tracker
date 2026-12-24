// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { DownloadIcon, LinkIcon } from 'lucide-react';
import { SwitchField } from '@/components/common/fields';
import { PageLayout } from '@/components/common/PageLayout';
import { AddressValue } from '@/components/common/values';
import { useReportExport } from '@/components/reports/useReportExport';
import { AddButton } from '@/components/settings/AddButton';
import { CollectionActions, type CollectionAction } from '@/components/settings/CollectionActions';
import { CollectionTable, type Column } from '@/components/settings/CollectionTable';
import { LazyValue } from '@/components/settings/LazyValue';
import { SearchHeader } from '@/components/settings/SearchHeader';
import { SettingsMenu } from '@/components/settings/SettingsMenu';
import { useCollection } from '@/components/settings/useCollection';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import { useDeviceReadonly, useManager } from '@/lib/permissions';
import { usePreference } from '@/lib/preferences';
import type { Device } from '@/lib/types';
import { usePersistedState } from '@/lib/use-persisted-state';
import { formatAddress, formatStatus, formatTime } from '@/lib/util/formatter';
import { useGroupsStore, useSessionStore } from '@/store';

function DeviceAddress({ deviceId }: { deviceId: number }) {
  const position = useSessionStore((state) => state.positions[deviceId]);
  return (
    position && (
      <AddressValue
        latitude={position.latitude}
        longitude={position.longitude}
        originalAddress={position.address}
      />
    )
  );
}

export default function DevicesPage() {
  const t = useTranslation();
  const navigate = useNavigate();
  const manager = useManager();
  const deviceReadonly = useDeviceReadonly();
  const groups = useGroupsStore((state) => state.items);
  const coordinateFormat = usePreference('coordinateFormat');
  const exportReport = useReportExport();
  const [showAll, setShowAll] = usePersistedState('showAllDevices', false);
  const { items, hasMore, sentinelRef, keyword, setKeyword, reload } = useCollection('devices', {
    all: showAll,
  });

  const groupName = ({ groupId }: Device) => (groupId ? groups[groupId]?.name : undefined);

  const handleExport = useCatch(async () => {
    const { positions } = useSessionStore.getState();
    const title = t('deviceTitle');
    const rows = items.map((item) => {
      const position = positions[item.id];
      return {
        [t('sharedName')]: item.name,
        [t('deviceIdentifier')]: item.uniqueId,
        [t('groupParent')]: groupName(item),
        [t('sharedPhone')]: item.phone,
        [t('deviceModel')]: item.model,
        [t('deviceContact')]: item.contact,
        [t('userExpirationTime')]: formatTime(item.expirationTime, 'date'),
        [t('deviceStatus')]: formatStatus(item.status, t),
        [t('deviceLastUpdate')]: formatTime(item.lastUpdate, 'minutes'),
        [t('positionAddress')]: position ? formatAddress(position, coordinateFormat) : '',
      };
    });
    await exportReport(title, 'devices', new Map([[title, rows]]), { format: 'xlsx' });
  });

  const connections: CollectionAction = {
    key: 'connections',
    title: t('sharedConnections'),
    icon: LinkIcon,
    handler: (id) => navigate(`/settings/device/${id}/connections`),
  };

  const columns: Column<Device>[] = [
    { title: t('sharedName'), cell: (item) => item.name },
    { title: t('deviceIdentifier'), cell: (item) => item.uniqueId },
    { title: t('groupParent'), cell: groupName },
    { title: t('sharedPhone'), cell: (item) => item.phone },
    { title: t('deviceModel'), cell: (item) => item.model },
    { title: t('deviceContact'), cell: (item) => item.contact },
    { title: t('userExpirationTime'), cell: (item) => formatTime(item.expirationTime, 'date') },
    {
      title: t('positionAddress'),
      cell: (item) => <DeviceAddress deviceId={item.id} />,
      className: 'min-w-48 whitespace-normal',
    },
  ];
  if (manager) {
    columns.push({
      title: t('settingsUsers'),
      cell: (item) => (
        <LazyValue
          load={async () =>
            (await api.list('users', { deviceId: item.id })).map((user) => user.name).join(', ')
          }
        />
      ),
    });
  }

  return (
    <PageLayout
      menu={<SettingsMenu />}
      breadcrumbs={['settingsTitle', 'deviceTitle']}
      actions={<AddButton editPath="/settings/device" />}
    >
      <SearchHeader keyword={keyword} setKeyword={setKeyword}>
        <SwitchField
          label={t('notificationAlways')}
          checked={showAll}
          onChange={setShowAll}
          disabled={!manager}
        />
        <Button variant="outline" size="sm" disabled={!items.length} onClick={handleExport}>
          <DownloadIcon />
          {t('reportExport')}
        </Button>
      </SearchHeader>
      <CollectionTable
        items={items}
        columns={columns}
        actions={(item) => (
          <CollectionActions
            itemId={item.id}
            itemName={item.name}
            editPath="/settings/device"
            endpoint="devices"
            onReload={reload}
            customActions={[connections]}
            readonly={deviceReadonly}
          />
        )}
        hasMore={hasMore}
        sentinelRef={sentinelRef}
      />
    </PageLayout>
  );
}
