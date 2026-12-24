'use client';

import { usePathname } from 'next/navigation';
import { PageLayout } from '@/components/common/PageLayout';
import { ReportsMenu } from '@/components/reports/ReportsMenu';
import { SettingsMenu } from '@/components/settings/SettingsMenu';
import { useTranslation } from '@/lib/i18n/provider';

/** Stands in for pages that nobody has made yet. Remove it with its route once all of them exist. */
export default function NotBuiltPage() {
  const t = useTranslation();
  const reports = usePathname().startsWith('/reports');
  return (
    <PageLayout
      menu={reports ? <ReportsMenu /> : <SettingsMenu />}
      breadcrumbs={[reports ? 'reportTitle' : 'settingsTitle']}
    >
      <p className="p-4 text-muted-foreground">{t('fleetNotBuilt')}</p>
    </PageLayout>
  );
}
