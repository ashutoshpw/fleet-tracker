'use client';

import { usePathname } from 'next/navigation';
import { PageLayout } from '@/components/common/PageLayout';
import { ReportsMenu } from '@/components/reports/ReportsMenu';
import { SettingsMenu } from '@/components/settings/SettingsMenu';
import { useTranslation } from '@/lib/i18n/provider';

/** Any address that has no page. */
export default function NotFoundPage() {
  const t = useTranslation();
  const reports = usePathname().startsWith('/reports');
  return (
    <PageLayout
      menu={reports ? <ReportsMenu /> : <SettingsMenu />}
      breadcrumbs={[reports ? 'reportTitle' : 'settingsTitle']}
    >
      <p className="p-4 text-muted-foreground">{t('fleetPageNotFound')}</p>
    </PageLayout>
  );
}
