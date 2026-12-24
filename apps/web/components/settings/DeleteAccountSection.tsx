// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { Trash2Icon } from 'lucide-react';
import { TextField } from '@/components/common/fields';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useUser } from '@/store';
import { FormSection } from './FormSection';

/** Lets people delete their own account, once they have typed its email address. */
export function DeleteAccountSection() {
  const t = useTranslation();
  const user = useUser();
  const [email, setEmail] = useState('');
  const [failed, setFailed] = useState(false);

  const handleDelete = useCatch(async () => {
    if (email !== user.email) {
      setFailed(true);
      return;
    }
    setFailed(false);
    await api.remove('users', user.id);
    // Loads the page anew on purpose, which leaves nothing of this user in memory.
    // eslint-disable-next-line @next/next/no-location-assign-relative-destination
    window.location.assign('/login');
  });

  return (
    <FormSection title={<span className="text-destructive">{t('userDeleteAccount')}</span>}>
      <TextField
        label={t('userEmail')}
        value={email}
        onChange={setEmail}
        error={failed}
        autoComplete="off"
        onKeyDown={(event) => {
          // Enter would save the form around this section.
          if (event.key === 'Enter') {
            event.preventDefault();
          }
        }}
      />
      <Button
        variant="outline"
        className="text-destructive hover:text-destructive"
        onClick={handleDelete}
      >
        <Trash2Icon />
        {t('userDeleteAccount')}
      </Button>
    </FormSection>
  );
}
