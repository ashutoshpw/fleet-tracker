// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import Link from 'next/link';
import { PlusIcon } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/lib/i18n/provider';
import { useRestriction } from '@/lib/permissions';

/** Opens the page for a new item. Goes into the `actions` of `PageLayout`. */
export function AddButton({ editPath, disabled }: { editPath: string; disabled?: boolean }) {
  const t = useTranslation();
  const readonly = useRestriction('readonly');

  if (readonly || disabled) {
    return null;
  }
  return (
    <Button asChild size="sm">
      <Link href={editPath}>
        <PlusIcon />
        {t('sharedAdd')}
      </Link>
    </Button>
  );
}
