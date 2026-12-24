// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useId, useRef, type ReactNode } from 'react';
import { UploadIcon, XIcon } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/lib/i18n/provider';
import { Field } from './fields';
import { IconButton } from './IconButton';

interface Props {
  label: ReactNode;
  /** The chosen file, or the name of one that is stored already. */
  value: File | string | null | undefined;
  onChange: (file: File | null) => void;
  accept?: string;
  disabled?: boolean;
}

export function FileInput({ label, value, onChange, accept, disabled }: Props) {
  const t = useTranslation();
  const id = useId();
  const input = useRef<HTMLInputElement>(null);
  const name = typeof value === 'string' ? value : value?.name;

  return (
    <Field label={label} id={id}>
      <input
        ref={input}
        type="file"
        accept={accept}
        disabled={disabled}
        className="hidden"
        onChange={(event) => {
          onChange(event.target.files?.[0] ?? null);
          // Lets the same file be chosen again.
          event.target.value = '';
        }}
      />
      <div className="flex gap-1">
        <Button
          id={id}
          variant="outline"
          disabled={disabled}
          className="min-w-0 flex-1 justify-start font-normal"
          onClick={() => input.current?.click()}
        >
          <UploadIcon />
          <span className="truncate">{name || t('sharedSelectFile')}</span>
        </Button>
        {name && !disabled && (
          <IconButton label={t('fleetClear')} size="icon" onClick={() => onChange(null)}>
            <XIcon />
          </IconButton>
        )}
      </div>
    </Field>
  );
}
