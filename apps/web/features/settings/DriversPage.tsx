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

export default function DriversPage() {
  const t = useTranslation();
  const { items, hasMore, sentinelRef, keyword, setKeyword, reload } = useCollection('drivers');

  return (
    <PageLayout
      menu={<SettingsMenu />}
      breadcrumbs={['settingsTitle', 'sharedDrivers']}
      actions={<AddButton editPath="/settings/driver" />}
    >
      <SearchHeader keyword={keyword} setKeyword={setKeyword} />
      <CollectionTable
        items={items}
        columns={[
          { title: t('sharedName'), cell: (item) => item.name },
          { title: t('deviceIdentifier'), cell: (item) => item.uniqueId },
        ]}
        actions={(item) => (
          <CollectionActions
            itemId={item.id}
            itemName={item.name}
            editPath="/settings/driver"
            endpoint="drivers"
            onReload={reload}
          />
        )}
        hasMore={hasMore}
        sentinelRef={sentinelRef}
      />
    </PageLayout>
  );
}
