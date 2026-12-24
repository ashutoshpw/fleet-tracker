// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { LinkIcon, SendIcon, Share2Icon } from 'lucide-react';
import { PageLayout } from '@/components/common/PageLayout';
import { AddButton } from '@/components/settings/AddButton';
import { CollectionActions, type CollectionAction } from '@/components/settings/CollectionActions';
import { CollectionTable } from '@/components/settings/CollectionTable';
import { SearchHeader } from '@/components/settings/SearchHeader';
import { SettingsMenu } from '@/components/settings/SettingsMenu';
import { useCollection } from '@/components/settings/useCollection';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import { useRestriction } from '@/lib/permissions';
import { useServer, useUser } from '@/store';

export default function GroupsPage() {
  const t = useTranslation();
  const navigate = useNavigate();
  const limitCommands = useRestriction('limitCommands');
  const shareDisabled = useServer().attributes.disableShare;
  const { temporary } = useUser();
  const { items, hasMore, sentinelRef, keyword, setKeyword, reload } = useCollection('groups');

  const actions: CollectionAction[] = [
    {
      key: 'connections',
      title: t('sharedConnections'),
      icon: LinkIcon,
      handler: (id) => navigate(`/settings/group/${id}/connections`),
    },
  ];
  if (!limitCommands) {
    actions.push({
      key: 'command',
      title: t('deviceCommand'),
      icon: SendIcon,
      handler: (id) => navigate(`/settings/group/${id}/command`),
    });
  }
  if (!shareDisabled && !temporary) {
    actions.push({
      key: 'share',
      title: t('sharedShare'),
      icon: Share2Icon,
      handler: (id) => navigate(`/settings/group/${id}/share`),
    });
  }

  return (
    <PageLayout
      menu={<SettingsMenu />}
      breadcrumbs={['settingsTitle', 'settingsGroups']}
      actions={<AddButton editPath="/settings/group" />}
    >
      <SearchHeader keyword={keyword} setKeyword={setKeyword} />
      <CollectionTable
        items={items}
        columns={[{ title: t('sharedName'), cell: (item) => item.name }]}
        actions={(item) => (
          <CollectionActions
            itemId={item.id}
            itemName={item.name}
            editPath="/settings/group"
            endpoint="groups"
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
