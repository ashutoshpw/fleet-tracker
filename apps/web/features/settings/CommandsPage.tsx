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
import { useRestriction } from '@/lib/permissions';
import { formatBoolean } from '@/lib/util/formatter';
import { prefixString } from '@/lib/util/string-utils';
import type { Command } from '@/lib/types';

export default function CommandsPage() {
  const t = useTranslation();
  const limitCommands = useRestriction('limitCommands');
  const { items, hasMore, sentinelRef, keyword, setKeyword, reload } = useCollection('commands');

  const actions = (item: Command) => (
    <CollectionActions
      itemId={item.id}
      itemName={item.description ?? undefined}
      editPath="/settings/command"
      endpoint="commands"
      onReload={reload}
    />
  );

  return (
    <PageLayout
      menu={<SettingsMenu />}
      breadcrumbs={['settingsTitle', 'sharedSavedCommands']}
      actions={<AddButton editPath="/settings/command" disabled={limitCommands} />}
    >
      <SearchHeader keyword={keyword} setKeyword={setKeyword} />
      <CollectionTable
        items={items}
        columns={[
          { title: t('sharedDescription'), cell: (item) => item.description },
          { title: t('sharedType'), cell: (item) => t(prefixString('command', item.type)) },
          { title: t('commandSendSms'), cell: (item) => formatBoolean(item.textChannel, t) },
        ]}
        actions={limitCommands ? undefined : actions}
        hasMore={hasMore}
        sentinelRef={sentinelRef}
      />
    </PageLayout>
  );
}
