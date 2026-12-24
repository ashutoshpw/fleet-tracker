// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { LinkIcon, SendIcon, Share2Icon } from 'lucide-react';
import { PageLayout } from '@/components/common/PageLayout';
import { TableShimmer } from '@/components/common/TableShimmer';
import { AddButton } from '@/components/settings/AddButton';
import { CollectionActions, type CollectionAction } from '@/components/settings/CollectionActions';
import { SearchHeader } from '@/components/settings/SearchHeader';
import { SettingsMenu } from '@/components/settings/SettingsMenu';
import { useCollection } from '@/components/settings/useCollection';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table';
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
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>{t('sharedName')}</TableHead>
            <TableHead className="w-px" />
          </TableRow>
        </TableHeader>
        <TableBody>
          {items.map((item) => (
            <TableRow key={item.id}>
              <TableCell>{item.name}</TableCell>
              <TableCell>
                <CollectionActions
                  itemId={item.id}
                  itemName={item.name}
                  editPath="/settings/group"
                  endpoint="groups"
                  onReload={reload}
                  customActions={actions}
                />
              </TableCell>
            </TableRow>
          ))}
          {hasMore && <TableShimmer ref={sentinelRef} columns={2} endAction />}
          {!hasMore && !items.length && (
            <TableRow className="hover:bg-transparent">
              <TableCell colSpan={2} className="h-24 text-center text-muted-foreground">
                {t('sharedNoData')}
              </TableCell>
            </TableRow>
          )}
        </TableBody>
      </Table>
    </PageLayout>
  );
}
