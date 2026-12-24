// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import dayjs from 'dayjs';
import { PageLayout } from '@/components/common/PageLayout';
import { AddButton } from '@/components/settings/AddButton';
import { CollectionActions } from '@/components/settings/CollectionActions';
import { CollectionTable } from '@/components/settings/CollectionTable';
import { SearchHeader } from '@/components/settings/SearchHeader';
import { SettingsMenu } from '@/components/settings/SettingsMenu';
import { useCollection } from '@/components/settings/useCollection';
import { usePositionAttributes } from '@/lib/attributes/usePositionAttributes';
import { useTranslation } from '@/lib/i18n/provider';
import { useAttributeUnits } from '@/lib/preferences';
import type { Maintenance } from '@/lib/types';
import { attributeUnitString, formatAttributeNumber } from '@/lib/util/attribute-units';
import { dayMs, isTimeType } from '@/lib/util/maintenance';

export default function MaintenancesPage() {
  const t = useTranslation();
  const units = useAttributeUnits();
  const positionAttributes = usePositionAttributes(t);
  const { items, hasMore, sentinelRef, keyword, setKeyword, reload } = useCollection('maintenance');

  const formatValue = ({ type }: Maintenance, value: number) => {
    const dataType = positionAttributes[type]?.dataType;
    const unit = attributeUnitString(dataType, units, t);
    return [formatAttributeNumber(value, dataType, units), unit]
      .filter((it) => it != null)
      .join(' ');
  };

  return (
    <PageLayout
      menu={<SettingsMenu />}
      breadcrumbs={['settingsTitle', 'sharedMaintenance']}
      actions={<AddButton editPath="/settings/maintenance" />}
    >
      <SearchHeader keyword={keyword} setKeyword={setKeyword} />
      <CollectionTable
        items={items}
        columns={[
          { title: t('sharedName'), cell: (item) => item.name },
          {
            title: t('sharedType'),
            cell: (item) => positionAttributes[item.type]?.name ?? item.type,
          },
          {
            title: t('maintenanceStart'),
            cell: (item) =>
              isTimeType(item.type)
                ? dayjs(item.start).locale('en').format('YYYY-MM-DD')
                : formatValue(item, item.start),
          },
          {
            title: t('maintenancePeriod'),
            cell: (item) =>
              isTimeType(item.type)
                ? `${item.period / dayMs} ${t('sharedDays')}`
                : formatValue(item, item.period),
          },
        ]}
        actions={(item) => (
          <CollectionActions
            itemId={item.id}
            itemName={item.name}
            editPath="/settings/maintenance"
            endpoint="maintenance"
            onReload={reload}
          />
        )}
        hasMore={hasMore}
        sentinelRef={sentinelRef}
      />
    </PageLayout>
  );
}
