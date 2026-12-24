'use client';

import Link from 'next/link';
import { TextField } from '@/components/common/fields';
import { Button } from '@/components/ui/button';
import { useFleetAccount } from '@/lib/fleet-account';
import { useTranslation } from '@/lib/i18n/provider';
import { FormSection } from './FormSection';

/** Which organization the signed-in user belongs to. Nothing on a stock Traccar server. */
export function OrganizationSection() {
  const t = useTranslation();
  const account = useFleetAccount();

  // Only one organization exists in single mode, so there is nothing to tell.
  if (!account || (account.mode === 'single' && !account.platformAdmin)) {
    return null;
  }
  return (
    <FormSection title={t('fleetOrganization')}>
      <TextField label={t('sharedName')} value={account.tenant.name} readOnly />
      {account.platformAdmin && (
        <Button asChild variant="outline">
          <Link href="/settings/tenants">{t('fleetOrganizations')}</Link>
        </Button>
      )}
    </FormSection>
  );
}
