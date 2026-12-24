import { describe, expect, test } from 'bun:test';
import { readdirSync } from 'node:fs';
import { join } from 'node:path';
import en from '@/lib/i18n/l10n/en.json';
import { detectLanguage, languages, type Language } from '@/lib/i18n/languages';
import { loadLocale } from '@/lib/i18n/locales';
import { createTranslate } from '@/lib/i18n/provider';

const codes = Object.keys(languages) as Language[];

describe('translations', () => {
  test('every file is a language that can be chosen', () => {
    const files = readdirSync(join(import.meta.dir, '../../lib/i18n/l10n'));
    expect(files.map((file) => file.replace('.json', '')).sort()).toEqual([...codes].sort());
  });

  test.each(codes)('%s has the same keys as English and no other product name', async (code) => {
    const { data, dayjsName } = await loadLocale(code);
    expect(Object.keys(data).sort()).toEqual(Object.keys(en).sort());
    expect(Object.values(data).filter((text) => /traccar/i.test(text))).toEqual([]);
    expect(dayjsName).toBeTruthy();
  });

  test.each(codes)('%s keeps the placeholders of the texts', async (code) => {
    const { data } = await loadLocale(code);
    const placeholders = (text = '') => (text.match(/\{\w+\}/g) ?? []).sort();
    const wrong = Object.entries(en).filter(
      ([key, text]) =>
        key.startsWith('fleet') && placeholders(text).join() !== placeholders(data[key]).join(),
    );
    expect(wrong).toEqual([]);
  });

  test('unknown keys fall back to Fleet texts, then to the key', () => {
    const t = createTranslate({ sharedSave: 'Speichern' });
    expect(t('sharedSave')).toBe('Speichern');
    expect(t('sharedCancel')).toBe('Cancel');
    expect(t('fleetContinueWithEmail')).toBe('Continue with Email');
    expect(t('eventMadeUp')).toBe('eventMadeUp');
  });

  test('the browser language is matched with and without its region', () => {
    expect(detectLanguage(['pt-BR'])).toBe('pt_BR');
    expect(detectLanguage(['de-AT', 'en'])).toBe('de');
    expect(detectLanguage(['xx', 'fr-CA'])).toBe('fr');
    expect(detectLanguage([])).toBe('en');
  });
});
