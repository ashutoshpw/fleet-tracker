// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useCallback, useState } from 'react';
import { useSearchParams } from 'next/navigation';
import { RefreshCwIcon, XIcon } from 'lucide-react';
import { CheckboxField, NumberField, PasswordField, TextField } from '@/components/common/fields';
import { IconButton } from '@/components/common/IconButton';
import { TotpQrCodeButton } from '@/components/common/QrCodeDialog';
import { DeleteAccountSection } from '@/components/settings/DeleteAccountSection';
import { EditAttributesAccordion } from '@/components/settings/EditAttributesAccordion';
import { EditItemView, type Draft } from '@/components/settings/EditItemView';
import { ExpirationField } from '@/components/settings/ExpirationField';
import { FormSection } from '@/components/settings/FormSection';
import { LocationFields } from '@/components/settings/LocationFields';
import { OrganizationSection } from '@/components/settings/OrganizationSection';
import { PreferenceFields } from '@/components/settings/PreferenceFields';
import { RevokeTokenButton } from '@/components/settings/RevokeTokenButton';
import { api } from '@/lib/api';
import { useCommonUserAttributes } from '@/lib/attributes/useCommonUserAttributes';
import { useUserAttributes } from '@/lib/attributes/useUserAttributes';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useItemId } from '@/lib/navigation';
import { useAdministrator, useManager, useRestriction } from '@/lib/permissions';
import type { User } from '@/lib/types';
import { sessionActions, useServer, useUser } from '@/store';

/** The signed-in user's own account, or for managers the account of somebody else. */
export default function UserPage() {
  const t = useTranslation();
  const admin = useAdministrator();
  const manager = useManager();
  const fixedEmail = useRestriction('fixedEmail');
  const currentUser = useUser();
  const { registration, openIdForce, attributes: serverAttributes } = useServer();
  const { totpEnable, totpForce } = serverAttributes;
  const commonUserAttributes = useCommonUserAttributes(t);
  const userAttributes = useUserAttributes(t);
  const id = useItemId();

  // Other pages link here with the attribute that has to be filled in, such as the key of a map.
  const attribute = useSearchParams().get('attribute') ?? undefined;
  const withAttribute = useCallback(
    (user: Draft<User>): Draft<User> =>
      attribute && !(attribute in (user.attributes ?? {}))
        ? { ...user, attributes: { ...user.attributes, [attribute]: '' } }
        : user,
    [attribute],
  );
  const [item, setItem] = useState<Draft<User> | undefined>(() =>
    id === String(currentUser.id) ? withAttribute(currentUser) : undefined,
  );
  const initialize = useCallback(
    (initial: Draft<User>) => setItem(withAttribute(initial)),
    [withAttribute],
  );
  const [defaultItem] = useState(() => ({ attributes: {}, ...(admin && { deviceLimit: -1 }) }));

  const own = item?.id === currentUser.id;

  const generateTotpKey = useCatch(async () => {
    const totpKey = await api.totpKey();
    setItem((previous) => ({ ...previous, totpKey }));
  });

  return (
    <EditItemView
      endpoint="users"
      item={item}
      setItem={initialize}
      defaultItem={defaultItem}
      valid={Boolean(
        item?.name &&
        item.email &&
        (item.id || item.password || openIdForce) &&
        (admin || !totpForce || item.totpKey),
      )}
      onItemSaved={(saved) => {
        if (saved.id === currentUser.id) {
          sessionActions.updateUser(saved);
        }
      }}
      breadcrumbs={['settingsTitle', 'settingsUser']}
    >
      <FormSection title={t('sharedRequired')} defaultOpen={!attribute}>
        <TextField
          label={t('sharedName')}
          value={item?.name}
          onChange={(name) => setItem({ ...item, name })}
        />
        <TextField
          label={t('userEmail')}
          value={item?.email}
          onChange={(email) => setItem({ ...item, email })}
          disabled={fixedEmail && own}
        />
        {!openIdForce && (
          <PasswordField
            label={t('userPassword')}
            autoComplete="new-password"
            value={item?.password}
            onChange={(password) => setItem({ ...item, password })}
          />
        )}
        {totpEnable && (
          <div className="flex items-end gap-1">
            <TextField
              className="flex-1"
              label={t('loginTotpKey')}
              value={item?.totpKey}
              readOnly
              endAdornment={<TotpQrCodeButton email={item?.email} totpKey={item?.totpKey} />}
            />
            <IconButton label={t('fleetGenerate')} size="icon" onClick={generateTotpKey}>
              <RefreshCwIcon />
            </IconButton>
            <IconButton
              label={t('fleetClear')}
              size="icon"
              disabled={!item?.totpKey}
              onClick={() => setItem({ ...item, totpKey: null })}
            >
              <XIcon />
            </IconButton>
          </div>
        )}
      </FormSection>
      <FormSection title={t('sharedPreferences')}>
        <TextField
          type="tel"
          label={t('sharedPhone')}
          value={item?.phone}
          onChange={(phone) => setItem({ ...item, phone })}
        />
        <PreferenceFields
          item={item ?? {}}
          onChange={(changes) => setItem({ ...item, ...changes })}
        />
      </FormSection>
      <FormSection title={t('sharedLocation')}>
        <LocationFields
          item={item ?? {}}
          onChange={(changes) => setItem((previous) => ({ ...previous, ...changes }))}
        />
      </FormSection>
      <FormSection title={t('sharedPermissions')}>
        <ExpirationField
          value={item?.expirationTime}
          onChange={(expirationTime) => setItem({ ...item, expirationTime })}
          disabled={!manager}
        />
        <NumberField
          step={1}
          label={t('userDeviceLimit')}
          value={item?.deviceLimit ?? 0}
          onChange={(deviceLimit) => setItem({ ...item, deviceLimit })}
          disabled={!admin}
        />
        <NumberField
          step={1}
          label={t('userUserLimit')}
          value={item?.userLimit ?? 0}
          onChange={(userLimit) => setItem({ ...item, userLimit })}
          disabled={!admin}
        />
        <RevokeTokenButton />
        <div>
          <CheckboxField
            label={t('sharedDisabled')}
            checked={item?.disabled}
            onChange={(disabled) => setItem({ ...item, disabled })}
            disabled={!manager}
          />
          <CheckboxField
            label={t('userAdmin')}
            checked={item?.administrator}
            onChange={(administrator) => setItem({ ...item, administrator })}
            disabled={!admin}
          />
          <CheckboxField
            label={t('serverReadonly')}
            checked={item?.readonly}
            onChange={(readonly) => setItem({ ...item, readonly })}
            disabled={!manager}
          />
          <CheckboxField
            label={t('userDeviceReadonly')}
            checked={item?.deviceReadonly}
            onChange={(deviceReadonly) => setItem({ ...item, deviceReadonly })}
            disabled={!manager}
          />
          <CheckboxField
            label={t('userLimitCommands')}
            checked={item?.limitCommands}
            onChange={(limitCommands) => setItem({ ...item, limitCommands })}
            disabled={!manager}
          />
          <CheckboxField
            label={t('userDisableReports')}
            checked={item?.disableReports}
            onChange={(disableReports) => setItem({ ...item, disableReports })}
            disabled={!manager}
          />
          <CheckboxField
            label={t('userFixedEmail')}
            checked={item?.fixedEmail}
            onChange={(fixed) => setItem({ ...item, fixedEmail: fixed })}
            disabled={!manager}
          />
        </div>
      </FormSection>
      <EditAttributesAccordion
        attributes={item?.attributes}
        setAttributes={(attributes) => setItem({ ...item, attributes })}
        definitions={{ ...commonUserAttributes, ...userAttributes }}
        focusAttribute={attribute}
      />
      {own && <OrganizationSection />}
      {own && registration && !manager && <DeleteAccountSection />}
    </EditItemView>
  );
}
