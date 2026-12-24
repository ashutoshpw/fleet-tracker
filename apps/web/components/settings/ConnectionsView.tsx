// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { LinkField } from '@/components/common/LinkField';
import { useTranslation } from '@/lib/i18n/provider';
import type { TranslationKey } from '@/lib/i18n/types';
import { useItemId } from '@/lib/navigation';
import { useFeatures } from '@/lib/permissions';
import type { Notification } from '@/lib/types';
import { formatNotificationTitle } from '@/lib/util/formatter';
import { FormPage } from './FormPage';
import { FormSection } from './FormSection';

type Owner = 'device' | 'group' | 'user';

/** What the lists have in common. Each kind of object has only some of these. */
interface Item extends Pick<Notification, 'id' | 'description' | 'type' | 'attributes'> {
  name?: string;
  uniqueId?: string;
}

interface Connection {
  endpoint: string;
  /** The name of the linked ID in a permission. */
  keyLink: string;
  label: string;
  titleGetter?: (item: Item) => string;
  /** Lists devices and users without their attributes, because there can be thousands. */
  short?: boolean;
  hidden?: boolean;
}

const ownerTitles: Record<Owner, TranslationKey> = {
  device: 'sharedDevice',
  group: 'groupDialog',
  user: 'settingsUser',
};

/** Links everything else to one device, group or user. Each change is saved at once. */
export function ConnectionsView({ owner }: { owner: Owner }) {
  const t = useTranslation();
  const id = Number(useItemId());
  const features = useFeatures();
  const user = owner === 'user';

  const description = (item: Item) => item.description ?? '';
  const nameAndIdentifier = (item: Item) => `${item.name} (${item.uniqueId})`;

  const connections: Connection[] = [
    {
      endpoint: 'devices',
      keyLink: user ? 'deviceId' : 'linkedDeviceId',
      label: t('deviceTitle'),
      titleGetter: user ? nameAndIdentifier : undefined,
      short: user,
      hidden: owner === 'group',
    },
    { endpoint: 'groups', keyLink: 'groupId', label: t('settingsGroups'), hidden: !user },
    { endpoint: 'geofences', keyLink: 'geofenceId', label: t('sharedGeofences') },
    {
      endpoint: 'notifications',
      keyLink: 'notificationId',
      label: t('sharedNotifications'),
      titleGetter: (item) => formatNotificationTitle(t, item, user),
    },
    { endpoint: 'calendars', keyLink: 'calendarId', label: t('sharedCalendars'), hidden: !user },
    {
      endpoint: 'users',
      keyLink: 'managedUserId',
      label: t('settingsUsers'),
      short: true,
      hidden: !user,
    },
    {
      endpoint: 'attributes/computed',
      keyLink: 'attributeId',
      label: t('sharedComputedAttributes'),
      titleGetter: description,
      hidden: !user && features.disableComputedAttributes,
    },
    {
      endpoint: 'drivers',
      keyLink: 'driverId',
      label: t('sharedDrivers'),
      titleGetter: nameAndIdentifier,
      hidden: !user && features.disableDrivers,
    },
    {
      endpoint: 'commands',
      keyLink: 'commandId',
      label: t('sharedSavedCommands'),
      titleGetter: description,
      hidden: !user && features.disableSavedCommands,
    },
    {
      endpoint: 'maintenance',
      keyLink: 'maintenanceId',
      label: t('sharedMaintenance'),
      hidden: !user && features.disableMaintenance,
    },
    { endpoint: 'points', keyLink: 'pointId', label: t('sharedPoints'), hidden: !user },
  ];

  const address = (endpoint: string, query: Record<string, string | number>, short?: boolean) => {
    const search = new URLSearchParams(
      Object.entries({ ...query, ...(short && { excludeAttributes: 'true' }) }).map(
        ([key, value]) => [key, String(value)],
      ),
    ).toString();
    return search ? `${endpoint}?${search}` : endpoint;
  };

  return (
    <FormPage breadcrumbs={['settingsTitle', ownerTitles[owner], 'sharedConnections']}>
      <FormSection title={t('sharedConnections')} defaultOpen>
        {connections
          .filter((connection) => !connection.hidden)
          .map(({ endpoint, keyLink, label, titleGetter, short }) => (
            <LinkField<Item>
              key={endpoint}
              label={label}
              endpointAll={address(endpoint, user ? { all: 'true' } : {}, short)}
              endpointLinked={address(endpoint, { [`${owner}Id`]: id }, short)}
              baseId={id}
              keyBase={`${owner}Id`}
              keyLink={keyLink}
              titleGetter={titleGetter}
            />
          ))}
      </FormSection>
    </FormPage>
  );
}
