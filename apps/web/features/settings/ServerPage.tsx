// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { Trash2Icon } from 'lucide-react';
import { CheckboxField, TextField } from '@/components/common/fields';
import { FileInput } from '@/components/common/FileInput';
import { IconButton } from '@/components/common/IconButton';
import { RemoveDialog } from '@/components/common/RemoveDialog';
import { EditAttributesAccordion } from '@/components/settings/EditAttributesAccordion';
import { FormPage } from '@/components/settings/FormPage';
import { FormSection } from '@/components/settings/FormSection';
import { LocationFields } from '@/components/settings/LocationFields';
import { PreferenceFields } from '@/components/settings/PreferenceFields';
import { api } from '@/lib/api';
import { useCommonDeviceAttributes } from '@/lib/attributes/useCommonDeviceAttributes';
import { useCommonUserAttributes } from '@/lib/attributes/useCommonUserAttributes';
import { useServerAttributes } from '@/lib/attributes/useServerAttributes';
import { useAsyncTask, useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import type { Server } from '@/lib/types';
import { sessionActions, useServer } from '@/store';

/** Files that replace parts of the site, such as a logo. Each change is saved at once. */
function FilesSection() {
  const t = useTranslation();
  const [files, setFiles] = useState<string[]>([]);
  const [removed, setRemoved] = useState<string | null>(null);

  // The list can arrive after the first upload.
  const add = (names: string[]) =>
    setFiles((previous) => [...new Set([...previous, ...names])].sort());

  useAsyncTask(async ({ signal }) => add(await api.json('server/file', { signal })), []);

  const handleUpload = useCatch(async (file: File | null) => {
    if (file) {
      const path = `server/file/${encodeURIComponent(file.name)}`;
      await api.send(path, { method: 'POST', body: file });
      add([file.name]);
    }
  });

  return (
    <FormSection title={t('sharedFile')}>
      <FileInput label={t('sharedFile')} value={null} onChange={handleUpload} />
      {files.length > 0 && (
        <ul className="flex flex-col">
          {files.map((file) => (
            <li key={file} className="flex min-h-10 items-center gap-2 border-b last:border-0">
              <span className="min-w-0 flex-1 truncate" title={file}>
                {file}
              </span>
              <IconButton label={t('sharedRemove')} onClick={() => setRemoved(file)}>
                <Trash2Icon />
              </IconButton>
            </li>
          ))}
        </ul>
      )}
      <RemoveDialog
        open={removed !== null}
        endpoint="server/file"
        itemId={encodeURIComponent(removed ?? '')}
        itemName={removed ?? undefined}
        onResult={(done) => {
          if (done) {
            setFiles((previous) => previous.filter((file) => file !== removed));
          }
          setRemoved(null);
        }}
      />
    </FormSection>
  );
}

export default function ServerPage() {
  const t = useTranslation();
  const navigate = useNavigate();
  const commonUserAttributes = useCommonUserAttributes(t);
  const commonDeviceAttributes = useCommonDeviceAttributes(t);
  const serverAttributes = useServerAttributes(t);
  const original = useServer();
  const [item, setItem] = useState<Server>(original);
  const [saving, setSaving] = useState(false);

  const update = (changes: Partial<Server>) => setItem((previous) => ({ ...previous, ...changes }));

  const handleSave = useCatch(async () => {
    setSaving(true);
    try {
      sessionActions.updateServer(await api.json<Server>('server', { method: 'PUT', json: item }));
      navigate(-1);
    } finally {
      setSaving(false);
    }
  });

  return (
    <FormPage
      breadcrumbs={['settingsTitle', 'settingsServer']}
      onSubmit={handleSave}
      valid={!saving}
    >
      <FormSection title={t('sharedPreferences')} defaultOpen>
        <TextField
          label={t('mapCustomLabel')}
          value={item.mapUrl}
          onChange={(mapUrl) => update({ mapUrl })}
        />
        <TextField
          label={t('mapOverlayCustom')}
          value={item.overlayUrl}
          onChange={(overlayUrl) => update({ overlayUrl })}
        />
        <PreferenceFields
          item={item}
          onChange={({ attributes, ...changes }) =>
            update({ ...changes, attributes: { ...item.attributes, ...attributes } })
          }
        />
        <TextField
          label={t('serverAnnouncement')}
          value={item.announcement}
          onChange={(announcement) => update({ announcement })}
        />
        <CheckboxField
          label={t('serverForceSettings')}
          checked={item.forceSettings}
          onChange={(forceSettings) => update({ forceSettings })}
        />
      </FormSection>
      <FormSection title={t('sharedLocation')}>
        <LocationFields item={item} onChange={update} />
      </FormSection>
      <FormSection title={t('sharedPermissions')}>
        <div>
          <CheckboxField
            label={t('serverRegistration')}
            checked={item.registration}
            onChange={(registration) => update({ registration })}
          />
          <CheckboxField
            label={t('serverReadonly')}
            checked={item.readonly}
            onChange={(readonly) => update({ readonly })}
          />
          <CheckboxField
            label={t('userDeviceReadonly')}
            checked={item.deviceReadonly}
            onChange={(deviceReadonly) => update({ deviceReadonly })}
          />
          <CheckboxField
            label={t('userLimitCommands')}
            checked={item.limitCommands}
            onChange={(limitCommands) => update({ limitCommands })}
          />
          <CheckboxField
            label={t('userDisableReports')}
            checked={item.disableReports}
            onChange={(disableReports) => update({ disableReports })}
          />
          <CheckboxField
            label={t('userFixedEmail')}
            checked={item.fixedEmail}
            onChange={(fixedEmail) => update({ fixedEmail })}
          />
        </div>
      </FormSection>
      <FilesSection />
      <EditAttributesAccordion
        attributes={item.attributes}
        setAttributes={(attributes) => update({ attributes })}
        definitions={{ ...commonUserAttributes, ...commonDeviceAttributes, ...serverAttributes }}
      />
    </FormPage>
  );
}
