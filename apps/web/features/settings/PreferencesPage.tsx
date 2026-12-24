// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useId, useState } from 'react';
import dayjs from 'dayjs';
import { CopyIcon, RefreshCwIcon } from 'lucide-react';
import { Combobox } from '@/components/common/Combobox';
import {
  CheckboxField,
  Field,
  OptionField,
  TextAreaField,
  TextField,
} from '@/components/common/fields';
import { SelectField, toggleValue } from '@/components/common/SelectField';
import { defaultMapStyles, useMapStyles } from '@/components/map/core/useMapStyles';
import { useMapOverlays } from '@/components/map/overlay/useMapOverlays';
import { FormPage } from '@/components/settings/FormPage';
import { FormSection } from '@/components/settings/FormSection';
import { RebootButton } from '@/components/settings/RebootButton';
import { useAlarmOptions, type AlarmOption } from '@/components/settings/useAlarmOptions';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { usePositionAttributes } from '@/lib/attributes/usePositionAttributes';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import { useAdministrator, useRestriction } from '@/lib/permissions';
import type { AttributeValue, UserAttributes } from '@/lib/types';
import { copyText } from '@/lib/util/clipboard';
import { prefixString, splitList } from '@/lib/util/string-utils';
import { version } from '@/package.json';
import { sessionActions, useServer, useSessionStore, useUser } from '@/store';

/** What the device list can show about a device. */
const deviceFields = [
  { id: 'name', name: 'sharedName' },
  { id: 'uniqueId', name: 'deviceIdentifier' },
  { id: 'phone', name: 'sharedPhone' },
  { id: 'model', name: 'deviceModel' },
  { id: 'contact', name: 'deviceContact' },
  { id: 'geofenceIds', name: 'sharedGeofence' },
  { id: 'driverUniqueId', name: 'sharedDriver' },
  { id: 'motion', name: 'positionMotion' },
];
type DeviceField = (typeof deviceFields)[number];

const defaultPositionItems = 'fixTime,address,speed,totalDistance';

interface MapLayer {
  id: string;
  title: string;
  available: boolean;
  attribute?: string;
}

interface MapLayersFieldProps {
  label: string;
  layers: readonly MapLayer[];
  value: string[];
  onChange: (ids: string[]) => void;
}

/** Chooses maps or overlays. One that lacks its key leads to the page where the key goes. */
function MapLayersField({ label, layers, value, onChange }: MapLayersFieldProps) {
  const t = useTranslation();
  const id = useId();
  const navigate = useNavigate();
  const user = useUser();

  const onToggle = (key: string) => {
    const layer = layers.find((it) => it.id === key);
    if (layer?.available || value.includes(key)) {
      onChange(toggleValue(value, key));
    } else if (layer?.attribute) {
      navigate(`/settings/user/${user.id}?attribute=${encodeURIComponent(layer.attribute)}`);
    }
  };

  return (
    <Field label={label} id={id}>
      <Combobox
        id={id}
        multiple
        options={layers.map((layer) => ({
          key: layer.id,
          title: layer.title,
          hint: !layer.available && layer.attribute ? t('fleetNeedsKey') : undefined,
        }))}
        selected={value}
        onToggle={onToggle}
        onClear={() => onChange([])}
      />
    </Field>
  );
}

function TokenSection() {
  const t = useTranslation();
  const [expiration, setExpiration] = useState(() =>
    dayjs().add(1, 'week').locale('en').format('YYYY-MM-DD'),
  );
  const [token, setToken] = useState('');

  const handleGenerate = useCatch(async () =>
    setToken(await api.session.token(dayjs(expiration).toDate())),
  );
  const handleCopy = useCatch(() => copyText(token, t));

  return (
    <FormSection title={t('userToken')}>
      <TextField
        type="date"
        label={t('userExpirationTime')}
        value={expiration}
        onChange={(value) => {
          setExpiration(value);
          setToken('');
        }}
      />
      <TextAreaField
        label={t('userToken')}
        className="[&_textarea]:font-mono [&_textarea]:break-all"
        rows={6}
        value={token}
        onChange={() => undefined}
        readOnly
      />
      <div className="flex gap-2">
        <Button
          variant="outline"
          className="flex-1"
          onClick={handleGenerate}
          disabled={Boolean(token) || !expiration}
        >
          <RefreshCwIcon />
          {t('fleetGenerate')}
        </Button>
        <Button variant="outline" className="flex-1" onClick={handleCopy} disabled={!token}>
          <CopyIcon />
          {t('sharedCopy')}
        </Button>
      </div>
    </FormSection>
  );
}

function InfoSection() {
  const t = useTranslation();
  const navigate = useNavigate();
  const admin = useAdministrator();
  const server = useServer();
  const socket = useSessionStore((state) => state.socket);

  return (
    <FormSection title={t('sharedInfoTitle')}>
      <TextField label={t('settingsAppVersion')} value={version} disabled />
      <TextField label={t('settingsServerVersion')} value={server.version || '-'} disabled />
      <TextField
        label={t('settingsConnection')}
        value={t(socket ? 'deviceStatusOnline' : 'deviceStatusOffline')}
        disabled
      />
      <Button variant="outline" onClick={() => navigate('/emulator')}>
        {t('sharedEmulator')}
      </Button>
      {admin && <RebootButton />}
    </FormSection>
  );
}

/** Settings that each user makes for themselves. Read-only users can only make a token. */
export default function PreferencesPage() {
  const t = useTranslation();
  const itemsId = useId();
  const navigate = useNavigate();
  const readonly = useRestriction('readonly');
  const user = useUser();
  const mapStyles = useMapStyles();
  const mapOverlays = useMapOverlays();
  const positionAttributes = usePositionAttributes(t);
  const alarms = useAlarmOptions();
  const [attributes, setAttributes] = useState<UserAttributes>(user.attributes);
  const [saving, setSaving] = useState(false);

  const setAttribute = (key: string, value: AttributeValue) =>
    setAttributes((previous) => ({ ...previous, [key]: value }));
  /** An empty list is a choice too, so only a missing one gets the default. */
  const list = (key: string, defaultValue = '') => splitList(attributes[key] ?? defaultValue);
  const setList = (key: string, values: readonly string[]) => setAttribute(key, values.join(','));

  const handleSave = useCatch(async () => {
    setSaving(true);
    try {
      sessionActions.updateUser(await api.update('users', { ...user, attributes }));
      navigate(-1);
    } finally {
      setSaving(false);
    }
  });

  if (readonly) {
    return (
      <FormPage breadcrumbs={['settingsTitle', 'sharedPreferences']}>
        <TokenSection />
      </FormPage>
    );
  }

  const positionItems = list('positionItems', defaultPositionItems);
  const positionOptions = [...new Set([...positionItems, ...Object.keys(positionAttributes)])].map(
    (key) => ({ key, title: positionAttributes[key]?.name ?? key }),
  );
  const toggleItem = (key: string) => setList('positionItems', toggleValue(positionItems, key));

  const whichDevices = [
    { value: 'none', label: t('sharedDisabled') },
    { value: 'selected', label: t('deviceSelected') },
    { value: 'all', label: t('notificationAlways') },
  ];
  const deviceFieldTitle = (field: DeviceField) => t(field.name);

  return (
    <FormPage
      breadcrumbs={['settingsTitle', 'sharedPreferences']}
      onSubmit={handleSave}
      valid={!saving}
    >
      <FormSection title={t('mapTitle')} defaultOpen>
        <MapLayersField
          label={t('mapActive')}
          layers={mapStyles}
          value={list('activeMapStyles', defaultMapStyles)}
          onChange={(ids) => setList('activeMapStyles', ids)}
        />
        <MapLayersField
          label={t('mapOverlay')}
          layers={mapOverlays}
          value={list('selectedMapOverlay')}
          onChange={(ids) => setList('selectedMapOverlay', ids)}
        />
        <Field label={t('attributePopupInfo')} id={itemsId}>
          <Combobox
            id={itemsId}
            multiple
            options={positionOptions}
            selected={positionItems}
            onToggle={toggleItem}
            onCreate={toggleItem}
            onClear={() => setList('positionItems', [])}
          />
        </Field>
        <OptionField
          label={t('mapLiveRoutes')}
          value={String(attributes.mapLiveRoutes || 'none')}
          onChange={(value) => setAttribute('mapLiveRoutes', value)}
          options={whichDevices}
        />
        <OptionField
          label={t('mapDirection')}
          value={String(attributes.mapDirection || 'selected')}
          onChange={(value) => setAttribute('mapDirection', value)}
          options={whichDevices}
        />
        <div>
          <CheckboxField
            label={t('deviceFollow')}
            checked={Boolean(attributes.mapFollow ?? false)}
            onChange={(checked) => setAttribute('mapFollow', checked)}
          />
          <CheckboxField
            label={t('mapClustering')}
            checked={Boolean(attributes.mapCluster ?? true)}
            onChange={(checked) => setAttribute('mapCluster', checked)}
          />
          <CheckboxField
            label={t('mapOnSelect')}
            checked={Boolean(attributes.mapOnSelect ?? true)}
            onChange={(checked) => setAttribute('mapOnSelect', checked)}
          />
        </div>
      </FormSection>
      <FormSection title={t('deviceTitle')}>
        <SelectField<DeviceField, string>
          label={t('devicePrimaryInfo')}
          data={deviceFields}
          titleGetter={deviceFieldTitle}
          value={String(attributes.devicePrimary || 'name')}
          onChange={(value) => setAttribute('devicePrimary', value)}
          clearable={false}
        />
        <SelectField<DeviceField, string>
          label={t('deviceSecondaryInfo')}
          data={deviceFields}
          titleGetter={deviceFieldTitle}
          value={attributes.deviceSecondary as string | undefined}
          onChange={(value) => setAttribute('deviceSecondary', value ?? undefined)}
        />
      </FormSection>
      <FormSection title={t('sharedSound')}>
        <SelectField<{ type: string }, string>
          multiple
          label={t('eventsSoundEvents')}
          endpoint="notifications/types"
          keyGetter={(it) => it.type}
          titleGetter={(it) => t(prefixString('event', it.type))}
          value={list('soundEvents')}
          onChange={(values) => setList('soundEvents', values)}
        />
        <SelectField<AlarmOption, string>
          multiple
          label={t('eventsSoundAlarms')}
          data={alarms}
          keyGetter={(it) => it.key}
          value={list('soundAlarms', 'sos')}
          onChange={(values) => setList('soundAlarms', values)}
        />
      </FormSection>
      <TokenSection />
      <InfoSection />
    </FormPage>
  );
}
