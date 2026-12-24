'use client';

import { useReducer, useState } from 'react';
import { Trash2Icon } from 'lucide-react';
import { PageLayout } from '@/components/common/PageLayout';
import { AddButton } from '@/components/settings/AddButton';
import { CollectionActions } from '@/components/settings/CollectionActions';
import { CollectionTable } from '@/components/settings/CollectionTable';
import { RemoveTenantDialog } from '@/components/settings/RemoveTenantDialog';
import { SearchHeader } from '@/components/settings/SearchHeader';
import { SettingsMenu } from '@/components/settings/SettingsMenu';
import { api } from '@/lib/api';
import { useFleetAccount } from '@/lib/fleet-account';
import { useAsyncTask } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import type { Tenant } from '@/lib/types';
import { formatBoolean, formatTime } from '@/lib/util/formatter';

/** The organizations on this server, for platform administrators. */
export default function TenantsPage() {
  const t = useTranslation();
  const account = useFleetAccount();
  const [items, setItems] = useState<Tenant[]>([]);
  const [loading, setLoading] = useState(true);
  const [keyword, setKeyword] = useState('');
  const [removing, setRemoving] = useState<Tenant | null>(null);
  const [reloadKey, reload] = useReducer((count: number) => count + 1, 0);

  useAsyncTask(
    async ({ signal }) => {
      void reloadKey;
      try {
        setItems(await api.list('fleet/tenants', undefined, signal));
      } finally {
        if (!signal.aborted) {
          setLoading(false);
        }
      }
    },
    [reloadKey],
  );

  const needle = keyword.trim().toLocaleLowerCase();
  // The server refuses to remove the first organization and the one the user belongs to.
  const isKept = (item: Tenant) => item.id === items[0]?.id || item.id === account?.tenant.id;

  return (
    <PageLayout
      menu={<SettingsMenu />}
      breadcrumbs={['settingsTitle', 'fleetOrganizations']}
      actions={<AddButton editPath="/settings/tenant" />}
    >
      <SearchHeader keyword={keyword} setKeyword={setKeyword} />
      <CollectionTable
        items={items.filter((item) => item.name.toLocaleLowerCase().includes(needle))}
        columns={[
          { title: t('sharedName'), cell: (item) => item.name },
          { title: t('settingsUsers'), cell: (item) => item.users, className: 'tabular-nums' },
          { title: t('deviceTitle'), cell: (item) => item.devices, className: 'tabular-nums' },
          { title: t('fleetCreated'), cell: (item) => formatTime(item.createdAt, 'date') },
          { title: t('sharedDisabled'), cell: (item) => formatBoolean(item.disabled, t) },
        ]}
        actions={(item) => (
          <CollectionActions
            itemId={item.id}
            editPath="/settings/tenant"
            customActions={
              isKept(item)
                ? []
                : [
                    {
                      key: 'remove',
                      title: t('sharedRemove'),
                      icon: Trash2Icon,
                      handler: () => setRemoving(item),
                    },
                  ]
            }
          />
        )}
        hasMore={loading}
      />
      {removing && (
        <RemoveTenantDialog
          tenant={removing}
          onResult={(removed) => {
            setRemoving(null);
            if (removed) {
              reload();
            }
          }}
        />
      )}
    </PageLayout>
  );
}
