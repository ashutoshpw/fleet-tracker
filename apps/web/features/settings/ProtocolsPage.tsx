// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { PencilIcon } from 'lucide-react';
import { NumberField, OptionField } from '@/components/common/fields';
import { IconButton } from '@/components/common/IconButton';
import { PageLayout } from '@/components/common/PageLayout';
import { CollectionTable } from '@/components/settings/CollectionTable';
import { SearchHeader } from '@/components/settings/SearchHeader';
import { SettingsMenu } from '@/components/settings/SettingsMenu';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogFooter, DialogTitle } from '@/components/ui/dialog';
import { api } from '@/lib/api';
import { useAsyncTask, useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useAdministrator } from '@/lib/permissions';
import type { ProtocolSettings } from '@/lib/types';

type Transport = ProtocolSettings['transport'];

const transports: readonly Transport[] = ['DISABLED', 'TCP', 'UDP', 'ALL'];

/** The port of each device protocol. Administrators can change it. */
export default function ProtocolsPage() {
  const t = useTranslation();
  const admin = useAdministrator();
  const [items, setItems] = useState<ProtocolSettings[]>([]);
  const [loading, setLoading] = useState(true);
  const [keyword, setKeyword] = useState('');
  const [editing, setEditing] = useState<ProtocolSettings | null>(null);
  const [saving, setSaving] = useState(false);

  useAsyncTask(async ({ signal }) => {
    try {
      setItems(await api.json<ProtocolSettings[]>('protocols', { signal }));
    } finally {
      if (!signal.aborted) {
        setLoading(false);
      }
    }
  }, []);

  const transportName = (transport: Transport) => {
    switch (transport) {
      case 'DISABLED':
        return t('sharedDisabled');
      case 'ALL':
        return t('sharedAll');
      default:
        return transport;
    }
  };

  const handleSave = useCatch(async () => {
    if (!editing) {
      return;
    }
    setSaving(true);
    try {
      const updated = await api.json<ProtocolSettings>(`protocols/${editing.id}`, {
        method: 'PUT',
        json: editing,
      });
      setItems((previous) => previous.map((item) => (item.id === updated.id ? updated : item)));
      setEditing(null);
    } finally {
      setSaving(false);
    }
  });

  const needle = keyword.trim().toLowerCase();

  return (
    <PageLayout menu={<SettingsMenu />} breadcrumbs={['settingsTitle', 'settingsProtocols']}>
      <SearchHeader keyword={keyword} setKeyword={setKeyword} />
      <CollectionTable
        items={items.filter(
          ({ protocol, port }) =>
            protocol.toLowerCase().includes(needle) || String(port).includes(needle),
        )}
        columns={[
          { title: t('positionProtocol'), cell: (item) => item.protocol },
          { title: t('commandPort'), cell: (item) => item.port, className: 'tabular-nums' },
          { title: t('settingsTransport'), cell: (item) => transportName(item.transport) },
        ]}
        actions={
          admin
            ? (item) => (
                <div className="flex justify-end">
                  <IconButton
                    label={t('sharedEdit')}
                    className="text-muted-foreground"
                    onClick={() => setEditing(item)}
                  >
                    <PencilIcon />
                  </IconButton>
                </div>
              )
            : undefined
        }
        hasMore={loading}
      />
      {editing && (
        <Dialog open onOpenChange={(open) => !open && !saving && setEditing(null)}>
          <DialogContent aria-describedby={undefined} className="sm:max-w-sm">
            <DialogTitle>{editing.protocol}</DialogTitle>
            <NumberField
              label={t('commandPort')}
              step={1}
              min={0}
              max={65535}
              value={editing.port}
              onChange={(port) => setEditing({ ...editing, port })}
            />
            <OptionField
              label={t('settingsTransport')}
              value={editing.transport}
              onChange={(transport) => setEditing({ ...editing, transport })}
              options={transports.map((value) => ({ value, label: transportName(value) }))}
            />
            <DialogFooter>
              <Button variant="outline" disabled={saving} onClick={() => setEditing(null)}>
                {t('sharedCancel')}
              </Button>
              <Button disabled={saving} onClick={handleSave}>
                {t('sharedSave')}
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      )}
    </PageLayout>
  );
}
