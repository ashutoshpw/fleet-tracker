'use client';

import { useState } from 'react';
import { CheckboxField, PasswordField, TextField } from '@/components/common/fields';
import { EditItemView, type Draft } from '@/components/settings/EditItemView';
import { FormSection } from '@/components/settings/FormSection';
import { useFleetAccount } from '@/lib/fleet-account';
import { useTranslation } from '@/lib/i18n/provider';
import type { Tenant } from '@/lib/types';

const defaultItem: Draft<Tenant> = {};

/** Adds an organization together with its first administrator, or renames or disables one. */
export default function TenantPage() {
  const t = useTranslation();
  const account = useFleetAccount();
  const [item, setItem] = useState<Draft<Tenant>>();
  const isNew = !item?.id;

  return (
    <EditItemView
      endpoint="fleet/tenants"
      item={item}
      setItem={setItem}
      defaultItem={defaultItem}
      // Nobody could get into a new organization that has no administrator.
      valid={Boolean(item?.name?.trim() && (!isNew || item.email?.trim()))}
      breadcrumbs={['settingsTitle', 'fleetOrganization']}
    >
      <FormSection title={t('sharedRequired')} defaultOpen>
        <TextField
          label={t('sharedName')}
          value={item?.name}
          onChange={(name) => setItem({ ...item, name })}
          maxLength={128}
        />
        {!isNew && item.id !== account?.tenant.id && (
          <CheckboxField
            label={t('sharedDisabled')}
            checked={item.disabled}
            onChange={(disabled) => setItem({ ...item, disabled })}
          />
        )}
      </FormSection>
      {isNew && (
        <FormSection title={t('fleetFirstAdministrator')} defaultOpen>
          {/* Empty texts are refused, so they are left out of the request. */}
          <TextField
            label={t('sharedName')}
            value={item?.userName}
            onChange={(userName) => setItem({ ...item, userName: userName || undefined })}
            maxLength={128}
          />
          <TextField
            type="email"
            label={t('userEmail')}
            value={item?.email}
            onChange={(email) => setItem({ ...item, email: email || undefined })}
            maxLength={128}
          />
          <PasswordField
            label={t('userPassword')}
            helperText={t('fleetFirstPasswordHelp')}
            autoComplete="new-password"
            value={item?.password}
            onChange={(password) => setItem({ ...item, password: password || undefined })}
            maxLength={128}
          />
        </FormSection>
      )}
    </EditItemView>
  );
}
