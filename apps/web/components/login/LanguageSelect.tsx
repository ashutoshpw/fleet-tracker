// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { LanguagesIcon } from 'lucide-react';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import { languages, type Language } from '@/lib/i18n/languages';
import { useLocalization } from '@/lib/i18n/provider';
import { useServer } from '@/store';

/** Hidden when the administrator has set one language for everybody, or has switched it off. */
export function LanguageSelect() {
  const { language, setLocalLanguage, t } = useLocalization();
  const { attributes } = useServer();

  if (attributes.language || attributes['ui.disableLoginLanguage']) {
    return null;
  }
  return (
    <Select value={language} onValueChange={(value) => setLocalLanguage(value as Language)}>
      <SelectTrigger
        size="sm"
        aria-label={t('loginLanguage')}
        className="w-auto border-transparent bg-transparent hover:bg-accent"
      >
        <LanguagesIcon />
        <SelectValue />
      </SelectTrigger>
      <SelectContent align="end">
        {Object.entries(languages).map(([code, name]) => (
          <SelectItem key={code} value={code}>
            {name}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
