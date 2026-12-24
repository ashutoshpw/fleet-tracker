// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import dayjs from 'dayjs';
import { TextField } from '@/components/common/fields';
import { QrCodeDialog } from '@/components/common/QrCodeDialog';
import { RemoveDialog } from '@/components/common/RemoveDialog';
import { FormPage } from '@/components/settings/FormPage';
import { FormSection } from '@/components/settings/FormSection';
import { Button } from '@/components/ui/button';
import { api, type ShareType } from '@/lib/api';
import { useAsyncTask, useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useItemId } from '@/lib/navigation';
import type { ShareLink } from '@/lib/types';
import { copyText } from '@/lib/util/clipboard';
import { useDevicesStore, useGroupsStore } from '@/store';

const formatInput = (time: dayjs.Dayjs) => time.locale('en').format('YYYY-MM-DDTHH:mm');

/** Makes a link that shows one device or group to anyone who has it. */
export default function SharePage({ type }: { type: ShareType }) {
  const t = useTranslation();
  const id = useItemId() ?? '';
  const deviceName = useDevicesStore((state) => state.items[id]?.name);
  const groupName = useGroupsStore((state) => state.items[id]?.name);
  const name = type === 'group' ? groupName : deviceName;

  const [expiration, setExpiration] = useState(() => formatInput(dayjs().add(1, 'week')));
  /** Undefined until the server has answered. */
  const [share, setShare] = useState<ShareLink | null>();
  const [removing, setRemoving] = useState(false);
  const [showQr, setShowQr] = useState(false);
  const link = share ? `${window.location.origin}/?token=${encodeURIComponent(share.token)}` : '';
  const shownExpiration = share?.expiration ? formatInput(dayjs(share.expiration)) : '';

  useAsyncTask(async ({ signal }) => setShare(await api.share.get(type, id, signal)), [type, id]);

  const handleCreate = useCatch(async () =>
    setShare(await api.share.create(type, id, dayjs(expiration).toDate())),
  );

  const handleCopy = useCatch(() => copyText(link, t));

  return (
    <FormPage
      breadcrumbs={['sharedShare']}
      onSubmit={handleCopy}
      submitLabel={t('sharedCopy')}
      valid={Boolean(link)}
    >
      <FormSection title={t('sharedRequired')} defaultOpen>
        <TextField
          label={t(type === 'group' ? 'groupDialog' : 'sharedDevice')}
          value={name}
          disabled
        />
        <TextField
          type="datetime-local"
          label={t('userExpirationTime')}
          value={share ? shownExpiration : expiration}
          onChange={setExpiration}
          disabled={share !== null}
        />
        {share ? (
          <Button
            variant="outline"
            className="text-destructive hover:text-destructive"
            onClick={() => setRemoving(true)}
          >
            {t('sharedRemove')}
          </Button>
        ) : (
          <Button
            variant="outline"
            onClick={handleCreate}
            disabled={share === undefined || !expiration}
          >
            {t('reportShow')}
          </Button>
        )}
        <TextField
          label={t('sharedLink')}
          value={link}
          readOnly
          onFocus={(event) => event.target.select()}
        />
        <Button variant="outline" onClick={() => setShowQr(true)} disabled={!link}>
          {t('sharedQrCode')}
        </Button>
      </FormSection>
      {link && <QrCodeDialog open={showQr} onClose={() => setShowQr(false)} value={link} />}
      <RemoveDialog
        open={removing}
        endpoint={`share/${type}`}
        itemId={Number(id)}
        itemName={name}
        onResult={(removed) => {
          if (removed) {
            setShare(null);
          }
          setRemoving(false);
        }}
      />
    </FormPage>
  );
}
