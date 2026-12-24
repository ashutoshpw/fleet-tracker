// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { CheckboxField, OptionField, TextField } from '@/components/common/fields';
import { FormPage } from '@/components/settings/FormPage';
import { FormSection } from '@/components/settings/FormSection';
import { useSendCommand } from '@/components/settings/useSendCommand';
import { api } from '@/lib/api';
import { useTranslation } from '@/lib/i18n/provider';
import { useItemId } from '@/lib/navigation';
import { useServer } from '@/store';

const type = 'custom';

/** Sends a custom command to every device of a group. Other types depend on the device. */
export default function CommandGroupPage() {
  const t = useTranslation();
  const groupId = useItemId();
  const { textEnabled } = useServer();
  const [data, setData] = useState('');
  const [textChannel, setTextChannel] = useState(false);

  const { sending, handleSend } = useSendCommand(() =>
    api.commands.send({ type, textChannel, attributes: { data } }, { groupId }),
  );

  return (
    <FormPage
      breadcrumbs={['settingsTitle', 'deviceCommand']}
      onSubmit={handleSend}
      submitLabel={t('commandSend')}
      valid={Boolean(data) && !sending}
    >
      <FormSection title={t('sharedRequired')} defaultOpen>
        <OptionField
          label={t('sharedType')}
          value={type}
          onChange={() => undefined}
          options={[{ value: type, label: t('commandCustom') }]}
          disabled
        />
        <TextField label={t('commandData')} value={data} onChange={setData} />
        {textEnabled && (
          <CheckboxField
            label={t('commandSendSms')}
            checked={textChannel}
            onChange={setTextChannel}
          />
        )}
      </FormSection>
    </FormPage>
  );
}
