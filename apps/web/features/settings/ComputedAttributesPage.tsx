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
import { useAdministrator } from '@/lib/permissions';
import type { ComputedAttribute } from '@/lib/types';

export default function ComputedAttributesPage() {
  const t = useTranslation();
  const administrator = useAdministrator();
  const { items, hasMore, sentinelRef, keyword, setKeyword, reload } =
    useCollection('attributes/computed');

  const actions = (item: ComputedAttribute) => (
    <CollectionActions
      itemId={item.id}
      itemName={item.description}
      editPath="/settings/attribute"
      endpoint="attributes/computed"
      onReload={reload}
    />
  );

  return (
    <PageLayout
      menu={<SettingsMenu />}
      breadcrumbs={['settingsTitle', 'sharedComputedAttributes']}
      actions={<AddButton editPath="/settings/attribute" disabled={!administrator} />}
    >
      <SearchHeader keyword={keyword} setKeyword={setKeyword} />
      <CollectionTable
        items={items}
        columns={[
          { title: t('sharedDescription'), cell: (item) => item.description },
          { title: t('sharedAttribute'), cell: (item) => item.attribute },
          {
            title: t('sharedExpression'),
            cell: (item) => item.expression,
            className: 'max-w-md min-w-60 font-mono text-xs break-words whitespace-pre-wrap',
          },
          { title: t('sharedType'), cell: (item) => item.type },
        ]}
        actions={administrator ? actions : undefined}
        hasMore={hasMore}
        sentinelRef={sentinelRef}
      />
    </PageLayout>
  );
}
