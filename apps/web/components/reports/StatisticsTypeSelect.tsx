// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { usePathname } from 'next/navigation';
import { OptionField } from '@/components/common/fields';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';

/** Goes from the statistics of the server to those of the devices and back, for the same period. */
export function StatisticsTypeSelect() {
  const t = useTranslation();
  const navigate = useNavigate();
  const pathname = usePathname();
  return (
    <OptionField
      label={t('sharedType')}
      value={pathname}
      onChange={(path) => navigate(`${path}${window.location.search}`)}
      options={[
        { value: '/reports/statistics', label: t('settingsServer') },
        { value: '/reports/device-statistics', label: t('deviceTitle') },
      ]}
    />
  );
}
