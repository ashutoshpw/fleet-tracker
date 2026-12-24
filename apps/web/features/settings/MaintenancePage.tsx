// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import dayjs from 'dayjs';
import { NumberField, TextField } from '@/components/common/fields';
import { SelectField } from '@/components/common/SelectField';
import { EditAttributesAccordion } from '@/components/settings/EditAttributesAccordion';
import { EditItemView, type Draft } from '@/components/settings/EditItemView';
import { FormSection } from '@/components/settings/FormSection';
import { api } from '@/lib/api';
import { usePositionAttributes } from '@/lib/attributes/usePositionAttributes';
import { useTranslation } from '@/lib/i18n/provider';
import { useAttributeUnits } from '@/lib/preferences';
import type { Maintenance } from '@/lib/types';
import { attributeFromRaw, attributeToRaw, attributeUnitString } from '@/lib/util/attribute-units';
import { dayMs, isTimeType } from '@/lib/util/maintenance';
import { maintenancesActions } from '@/store';

/** Maintenance starts at a value and repeats after a period, such as every 10000 km. */
export default function MaintenancePage() {
  const t = useTranslation();
  const units = useAttributeUnits();
  const positionAttributes = usePositionAttributes(t);
  const [item, setItem] = useState<Draft<Maintenance>>();

  const type = item?.type;
  const byDate = isTimeType(type);
  const dataType = type ? positionAttributes[type]?.dataType : undefined;
  const unit = attributeUnitString(dataType, units, t);
  const withUnit = (label: string, unitName: string | undefined) =>
    unitName ? `${label} (${unitName})` : label;

  const fromRaw = (value = 0) => attributeFromRaw(value, dataType, units) as number;
  const toRaw = (value: number) => attributeToRaw(value, dataType, units) as number;

  const types = Object.entries(positionAttributes)
    .filter(([key, definition]) => definition.type === 'number' || isTimeType(key))
    .map(([id, { name }]) => ({ id, name }));

  return (
    <EditItemView
      endpoint="maintenance"
      item={item}
      setItem={setItem}
      valid={Boolean(item?.name && item.type && item.start && item.period)}
      onItemSaved={async () => maintenancesActions.refresh(await api.list('maintenance'))}
      breadcrumbs={['settingsTitle', 'sharedMaintenance']}
    >
      <FormSection title={t('sharedRequired')} defaultOpen>
        <TextField
          label={t('sharedName')}
          value={item?.name}
          onChange={(name) => setItem({ ...item, name })}
        />
        <SelectField<{ id: string; name: string }, string>
          label={t('sharedType')}
          data={types}
          value={type}
          onChange={(next) => setItem({ ...item, type: next ?? undefined, start: 0, period: 0 })}
          clearable={false}
        />
        {byDate ? (
          <TextField
            type="date"
            label={t('maintenanceStart')}
            value={item?.start ? dayjs(item.start).locale('en').format('YYYY-MM-DD') : ''}
            onChange={(date) => setItem({ ...item, start: date ? dayjs(date).valueOf() : 0 })}
          />
        ) : (
          <NumberField
            key={`start-${type}`}
            label={withUnit(t('maintenanceStart'), unit)}
            value={fromRaw(item?.start)}
            onChange={(start) => setItem({ ...item, start: toRaw(start) })}
          />
        )}
        <NumberField
          key={`period-${type}`}
          label={withUnit(t('maintenancePeriod'), byDate ? t('sharedDays') : unit)}
          value={byDate ? (item?.period ?? 0) / dayMs : fromRaw(item?.period)}
          onChange={(period) =>
            setItem({ ...item, period: byDate ? period * dayMs : toRaw(period) })
          }
        />
      </FormSection>
      <EditAttributesAccordion
        attributes={item?.attributes}
        setAttributes={(attributes) => setItem({ ...item, attributes })}
        definitions={{}}
      />
    </EditItemView>
  );
}
