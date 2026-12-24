// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import dayjs from 'dayjs';
import { TextField } from '@/components/common/fields';
import { useTranslation } from '@/lib/i18n/provider';

interface Props {
  value: string | null | undefined;
  /** Gets null when the date is cleared, which means "never". */
  onChange: (value: string | null) => void;
  disabled?: boolean;
}

/** The day on which an account or device stops working. */
export function ExpirationField({ value, onChange, disabled }: Props) {
  const t = useTranslation();
  return (
    <TextField
      type="date"
      label={t('userExpirationTime')}
      value={value ? dayjs(value).locale('en').format('YYYY-MM-DD') : ''}
      onChange={(date) => onChange(date ? dayjs(date).toISOString() : null)}
      disabled={disabled}
    />
  );
}
