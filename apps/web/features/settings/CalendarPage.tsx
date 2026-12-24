// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { OptionField, TextField } from '@/components/common/fields';
import { FileInput } from '@/components/common/FileInput';
import { SelectField } from '@/components/common/SelectField';
import { EditAttributesAccordion } from '@/components/settings/EditAttributesAccordion';
import { EditItemView, type Draft } from '@/components/settings/EditItemView';
import { FormSection } from '@/components/settings/FormSection';
import { api } from '@/lib/api';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import type { Calendar } from '@/lib/types';
import {
  createSimpleCalendar,
  frequencies,
  localTimeZone,
  parseSimpleCalendar,
  updateSimpleCalendar,
} from '@/lib/util/simple-calendar';
import { prefixString } from '@/lib/util/string-utils';
import { calendarsActions } from '@/store';

const weekdays = ['sunday', 'monday', 'tuesday', 'wednesday', 'thursday', 'friday', 'saturday'];
const monthDays = Array.from({ length: 31 }, (_, index) => {
  const day = String(index + 1);
  return { id: day, name: day };
});

const readAsBase64 = (file: File): Promise<string> =>
  new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const url = String(reader.result);
      resolve(url.slice(url.indexOf(',') + 1));
    };
    reader.onerror = () => reject(reader.error ?? new Error(file.name));
    reader.readAsDataURL(file);
  });

export default function CalendarPage() {
  const t = useTranslation();
  const [defaultItem] = useState(() => ({ data: createSimpleCalendar(), attributes: {} }));
  const [item, setItem] = useState<Draft<Calendar>>();
  const [file, setFile] = useState<File | null>(null);

  const data = item?.data ?? '';
  const simple = parseSimpleCalendar(data);
  const update = (changes: Parameters<typeof updateSimpleCalendar>[1]) =>
    setItem({ ...item, data: updateSimpleCalendar(data, changes) });

  /** Named only when the calendar was made in another time zone than this browser's. */
  const zoneHelp = (zone: string | undefined) => (zone === localTimeZone() ? undefined : zone);

  const handleFile = useCatch(async (next: File | null) => {
    setFile(next);
    const content = next ? await readAsBase64(next) : undefined;
    setItem((previous) => ({ ...previous, data: content }));
  });

  return (
    <EditItemView
      endpoint="calendars"
      item={item}
      setItem={setItem}
      defaultItem={defaultItem}
      valid={Boolean(item?.name && item.data)}
      onItemSaved={async () => calendarsActions.refresh(await api.list('calendars'))}
      breadcrumbs={['settingsTitle', 'sharedCalendar']}
    >
      <FormSection title={t('sharedRequired')} defaultOpen>
        <TextField
          label={t('sharedName')}
          value={item?.name}
          onChange={(name) => setItem({ ...item, name })}
        />
        <OptionField
          label={t('sharedType')}
          value={simple ? 'simple' : 'custom'}
          onChange={(type) => {
            setFile(null);
            setItem({ ...item, data: type === 'simple' ? createSimpleCalendar() : undefined });
          }}
          options={[
            { value: 'simple', label: t('calendarSimple') },
            { value: 'custom', label: t('reportCustom') },
          ]}
        />
        {simple ? (
          <>
            <TextField
              type="datetime-local"
              label={t('reportFrom')}
              helperText={zoneHelp(simple.startZone)}
              value={simple.start}
              onChange={(start) => update({ start })}
            />
            <TextField
              type="datetime-local"
              label={t('reportTo')}
              helperText={zoneHelp(simple.endZone)}
              value={simple.end}
              onChange={(end) => update({ end })}
            />
            <OptionField
              label={t('calendarRecurrence')}
              value={simple.frequency}
              onChange={(frequency) => update({ frequency })}
              options={frequencies.map((value) => ({
                value,
                label: t(prefixString('calendar', value.toLowerCase())),
              }))}
            />
            {(simple.frequency === 'WEEKLY' || simple.frequency === 'MONTHLY') && (
              <SelectField<{ id: string; name: string }, string>
                multiple
                label={t('calendarDays')}
                data={
                  simple.frequency === 'WEEKLY'
                    ? weekdays.map((day) => ({
                        id: day.slice(0, 2).toUpperCase(),
                        name: t(prefixString('calendar', day)),
                      }))
                    : monthDays
                }
                value={simple.days}
                onChange={(days) => update({ days })}
              />
            )}
          </>
        ) : (
          <FileInput
            label={t('sharedFile')}
            value={file ?? (item?.data && `${item.name || t('sharedCalendar')}.ics`)}
            onChange={handleFile}
          />
        )}
      </FormSection>
      <EditAttributesAccordion
        attributes={item?.attributes}
        setAttributes={(attributes) => setItem({ ...item, attributes })}
        definitions={{}}
      />
    </EditItemView>
  );
}
