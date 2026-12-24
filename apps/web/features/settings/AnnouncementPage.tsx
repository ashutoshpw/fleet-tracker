// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { TextAreaField, TextField } from '@/components/common/fields';
import { SelectField } from '@/components/common/SelectField';
import { FormPage } from '@/components/settings/FormPage';
import { FormSection } from '@/components/settings/FormSection';
import { api } from '@/lib/api';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import type { User } from '@/lib/types';
import { prefixString } from '@/lib/util/string-utils';

/** Sends a message to some users, or to everyone when none are chosen. */
export default function AnnouncementPage() {
  const t = useTranslation();
  const navigate = useNavigate();
  const [users, setUsers] = useState<number[]>([]);
  const [notificator, setNotificator] = useState<string | null>(null);
  const [subject, setSubject] = useState('');
  const [body, setBody] = useState('');
  const [sending, setSending] = useState(false);

  const handleSend = useCatch(async () => {
    setSending(true);
    try {
      await api.send(`notifications/send/${notificator}`, {
        method: 'POST',
        query: { userId: users },
        json: { subject, body },
      });
      navigate(-1);
    } finally {
      setSending(false);
    }
  });

  return (
    <FormPage
      breadcrumbs={['serverAnnouncement']}
      onSubmit={handleSend}
      submitLabel={t('commandSend')}
      valid={Boolean(notificator && subject && body) && !sending}
    >
      <FormSection title={t('sharedRequired')} defaultOpen>
        <SelectField<User>
          multiple
          label={t('settingsUsers')}
          placeholder={t('sharedAll')}
          endpoint="users"
          value={users}
          onChange={setUsers}
        />
        <SelectField<{ type: string }, string>
          label={t('notificationNotificators')}
          endpoint="notifications/notificators?announcement=true"
          keyGetter={(it) => it.type}
          titleGetter={(it) => t(prefixString('notificator', it.type))}
          value={notificator}
          onChange={setNotificator}
        />
        <TextField label={t('sharedSubject')} value={subject} onChange={setSubject} />
        <TextAreaField label={t('commandMessage')} value={body} onChange={setBody} />
      </FormSection>
    </FormPage>
  );
}
