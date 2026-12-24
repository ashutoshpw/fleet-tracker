// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { OptionField, TextField } from '@/components/common/fields';
import { SelectField } from '@/components/common/SelectField';
import { useMapStyles } from '@/components/map/core/useMapStyles';
import { useTranslation } from '@/lib/i18n/provider';
import type { Attributes, MapDefaults } from '@/lib/types';

interface Values extends Partial<Pick<MapDefaults, 'map' | 'coordinateFormat' | 'poiLayer'>> {
  attributes?: Attributes;
}

interface Props {
  item: Values;
  onChange: (changes: Values) => void;
}

const itself = (value: string) => value;

/** The map, units and time zone, which a user has as well as the server. */
export function PreferenceFields({ item, onChange }: Props) {
  const t = useTranslation();
  const mapStyles = useMapStyles();
  const { attributes = {} } = item;
  // An undefined value is left out of the request, which removes the attribute.
  const setAttribute = (key: string, value: string | undefined) =>
    onChange({ attributes: { ...attributes, [key]: value } });

  const unitField = (
    key: string,
    label: string,
    options: readonly { value: string; label: string }[],
  ) => (
    <OptionField
      label={label}
      value={String(attributes[key] || options[0]?.value)}
      onChange={(value) => setAttribute(key, value)}
      options={options}
    />
  );

  return (
    <>
      <SelectField
        label={t('mapDefault')}
        data={mapStyles.filter((style) => style.available)}
        titleGetter={(style) => style.title}
        value={item.map || 'openFreeMap'}
        onChange={(map) => onChange({ map })}
        clearable={false}
      />
      <OptionField
        label={t('settingsCoordinateFormat')}
        value={item.coordinateFormat || 'dd'}
        onChange={(coordinateFormat) => onChange({ coordinateFormat })}
        options={[
          { value: 'dd', label: t('sharedDecimalDegrees') },
          { value: 'ddm', label: t('sharedDegreesDecimalMinutes') },
          { value: 'dms', label: t('sharedDegreesMinutesSeconds') },
        ]}
      />
      {unitField('speedUnit', t('settingsSpeedUnit'), [
        { value: 'kn', label: t('sharedKn') },
        { value: 'kmh', label: t('sharedKmh') },
        { value: 'mph', label: t('sharedMph') },
      ])}
      {unitField('distanceUnit', t('settingsDistanceUnit'), [
        { value: 'km', label: t('sharedKm') },
        { value: 'mi', label: t('sharedMi') },
        { value: 'nmi', label: t('sharedNmi') },
      ])}
      {unitField('altitudeUnit', t('settingsAltitudeUnit'), [
        { value: 'm', label: t('sharedMeters') },
        { value: 'ft', label: t('sharedFeet') },
      ])}
      {unitField('volumeUnit', t('settingsVolumeUnit'), [
        { value: 'ltr', label: t('sharedLiter') },
        { value: 'usGal', label: t('sharedUsGallon') },
        { value: 'impGal', label: t('sharedImpGallon') },
      ])}
      <SelectField<string, string>
        label={t('sharedTimezone')}
        endpoint="server/timezones"
        keyGetter={itself}
        titleGetter={itself}
        value={attributes.timezone as string | undefined}
        onChange={(timezone) => setAttribute('timezone', timezone ?? undefined)}
      />
      <TextField
        label={t('mapPoiLayer')}
        value={item.poiLayer}
        onChange={(poiLayer) => onChange({ poiLayer })}
      />
    </>
  );
}
