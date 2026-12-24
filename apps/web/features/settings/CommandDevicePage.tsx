// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { BaseCommandView } from '@/components/settings/BaseCommandView';
import type { Draft } from '@/components/settings/EditItemView';
import { FormPage } from '@/components/settings/FormPage';
import { FormSection } from '@/components/settings/FormSection';
import { useSendCommand } from '@/components/settings/useSendCommand';
import { api } from '@/lib/api';
import { useTranslation } from '@/lib/i18n/provider';
import { useItemId } from '@/lib/navigation';
import type { Command } from '@/lib/types';

/** Sends one command to a device: a saved one, or a new one. */
export default function CommandDevicePage() {
  const t = useTranslation();
  const id = useItemId();
  const [savedId, setSavedId] = useState(0);
  const [item, setItem] = useState<Draft<Command>>({});

  const { sending, handleSend } = useSendCommand(async () => {
    const command = savedId ? await api.get('commands', savedId) : item;
    return api.commands.send({ ...command, deviceId: Number(id) });
  });

  return (
    <FormPage
      breadcrumbs={['settingsTitle', 'deviceCommand']}
      onSubmit={handleSend}
      submitLabel={t('commandSend')}
      valid={Boolean(savedId || item.type) && !sending}
    >
      <FormSection title={t('sharedRequired')} defaultOpen>
        <BaseCommandView
          deviceId={id}
          item={item}
          setItem={setItem}
          savedId={savedId}
          setSavedId={setSavedId}
        />
      </FormSection>
    </FormPage>
  );
}
