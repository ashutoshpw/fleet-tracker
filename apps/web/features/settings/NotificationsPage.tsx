// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { PageLayout } from '@/components/common/PageLayout';
import { AddButton } from '@/components/settings/AddButton';
import { CollectionActions } from '@/components/settings/CollectionActions';
import { CollectionTable } from '@/components/settings/CollectionTable';
import { SearchHeader } from '@/components/settings/SearchHeader';
import { SettingsMenu } from '@/components/settings/SettingsMenu';
import { useCollection } from '@/components/settings/useCollection';
import { useTranslation } from '@/lib/i18n/provider';
import type { AttributeValue } from '@/lib/types';
import { formatBoolean, formatNotificationTitle } from '@/lib/util/formatter';
import { prefixString, splitList } from '@/lib/util/string-utils';

export default function NotificationsPage() {
  const t = useTranslation();
  const { items, hasMore, sentinelRef, keyword, setKeyword, reload } =
    useCollection('notifications');

  const formatList = (prefix: string, value: AttributeValue) =>
    splitList(value)
      .map((it) => t(prefixString(prefix, it)))
      .join(', ');

  return (
    <PageLayout
      menu={<SettingsMenu />}
      breadcrumbs={['settingsTitle', 'sharedNotifications']}
      actions={<AddButton editPath="/settings/notification" />}
    >
      <SearchHeader keyword={keyword} setKeyword={setKeyword} />
      <CollectionTable
        items={items}
        columns={[
          { title: t('sharedDescription'), cell: (item) => item.description },
          { title: t('notificationType'), cell: (item) => t(prefixString('event', item.type)) },
          { title: t('notificationAlways'), cell: (item) => formatBoolean(item.always, t) },
          { title: t('sharedAlarms'), cell: (item) => formatList('alarm', item.attributes.alarms) },
          {
            title: t('notificationNotificators'),
            cell: (item) => formatList('notificator', item.notificators),
          },
        ]}
        actions={(item) => (
          <CollectionActions
            itemId={item.id}
            itemName={formatNotificationTitle(t, item)}
            editPath="/settings/notification"
            endpoint="notifications"
            onReload={reload}
          />
        )}
        hasMore={hasMore}
        sentinelRef={sentinelRef}
      />
    </PageLayout>
  );
}
