// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { LinkIcon, LogInIcon } from 'lucide-react';
import { SwitchField } from '@/components/common/fields';
import { PageLayout } from '@/components/common/PageLayout';
import { AddButton } from '@/components/settings/AddButton';
import { CollectionActions, type CollectionAction } from '@/components/settings/CollectionActions';
import { CollectionTable } from '@/components/settings/CollectionTable';
import { LazyValue } from '@/components/settings/LazyValue';
import { SearchHeader } from '@/components/settings/SearchHeader';
import { SettingsMenu } from '@/components/settings/SettingsMenu';
import { useCollection } from '@/components/settings/useCollection';
import { api } from '@/lib/api';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import { useManager } from '@/lib/permissions';
import { formatBoolean, formatTime } from '@/lib/util/formatter';

const filters = { excludeAttributes: true };

export default function UsersPage() {
  const t = useTranslation();
  const navigate = useNavigate();
  const manager = useManager();
  const { items, hasMore, sentinelRef, keyword, setKeyword, reload } = useCollection(
    'users',
    filters,
  );
  const [temporary, setTemporary] = useState(false);

  const loginAs = useCatch(async (userId: number) => {
    await api.session.loginAs(userId);
    // Loads the page anew on purpose, which leaves nothing of the previous user in memory.
    // eslint-disable-next-line @next/next/no-location-assign-relative-destination
    window.location.assign('/');
  });

  const actions: CollectionAction[] = [
    ...(manager
      ? [{ key: 'login', title: t('loginLogin'), icon: LogInIcon, handler: loginAs }]
      : []),
    {
      key: 'connections',
      title: t('sharedConnections'),
      icon: LinkIcon,
      handler: (id) => navigate(`/settings/user/${id}/connections`),
    },
  ];

  return (
    <PageLayout
      menu={<SettingsMenu />}
      breadcrumbs={['settingsTitle', 'settingsUsers']}
      actions={<AddButton editPath="/settings/user" />}
    >
      <SearchHeader keyword={keyword} setKeyword={setKeyword}>
        <SwitchField label={t('userTemporary')} checked={temporary} onChange={setTemporary} />
      </SearchHeader>
      <CollectionTable
        items={items.filter((item) => temporary || !item.temporary)}
        columns={[
          { title: t('sharedName'), cell: (item) => item.name },
          { title: t('userEmail'), cell: (item) => item.email },
          { title: t('userAdmin'), cell: (item) => formatBoolean(item.administrator, t) },
          { title: t('sharedDisabled'), cell: (item) => formatBoolean(item.disabled, t) },
          {
            title: t('userExpirationTime'),
            cell: (item) => formatTime(item.expirationTime, 'date'),
          },
          {
            title: t('deviceTitle'),
            cell: (item) => (
              <LazyValue
                load={async () => String((await api.list('devices', { userId: item.id })).length)}
              />
            ),
          },
        ]}
        actions={(item) => (
          <CollectionActions
            itemId={item.id}
            itemName={item.name}
            editPath="/settings/user"
            endpoint="users"
            onReload={reload}
            customActions={actions}
          />
        )}
        hasMore={hasMore}
        sentinelRef={sentinelRef}
      />
    </PageLayout>
  );
}
