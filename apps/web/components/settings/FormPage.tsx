// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import type { ReactNode } from 'react';
import { PageLayout } from '@/components/common/PageLayout';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/lib/i18n/provider';
import type { TranslationKey } from '@/lib/i18n/types';
import { useNavigate } from '@/lib/navigation';
import { SettingsMenu } from './SettingsMenu';

interface Props {
  breadcrumbs: readonly [TranslationKey, ...TranslationKey[]];
  menu?: ReactNode;
  /** Leave it out for a page that saves each change at once. It then has no buttons. */
  onSubmit?: () => void;
  /** Whether the form can be sent. */
  valid?: boolean;
  /** Default: "Save". */
  submitLabel?: string;
  children: ReactNode;
}

/** A page with one column of fields, and buttons that stay in view at the bottom. */
export function FormPage({
  breadcrumbs,
  menu = <SettingsMenu />,
  onSubmit,
  valid = true,
  submitLabel,
  children,
}: Props) {
  const t = useTranslation();
  const navigate = useNavigate();

  return (
    <PageLayout menu={menu} breadcrumbs={breadcrumbs}>
      <form
        className="mx-auto flex w-full max-w-lg flex-col gap-3 p-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (valid) {
            onSubmit?.();
          }
        }}
      >
        {children}
        {onSubmit && (
          <div className="sticky bottom-0 z-10 -mx-4 flex justify-end gap-2 border-t bg-background/95 px-4 py-3">
            <Button variant="outline" onClick={() => navigate(-1)}>
              {t('sharedCancel')}
            </Button>
            <Button type="submit" disabled={!valid}>
              {submitLabel ?? t('sharedSave')}
            </Button>
          </div>
        )}
      </form>
    </PageLayout>
  );
}
