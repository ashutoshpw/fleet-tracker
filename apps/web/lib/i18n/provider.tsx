// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { createContext, use, useEffect, useMemo, useState, type ReactNode } from 'react';
import { api } from '@/lib/api';
import { useAsyncTask } from '@/lib/hooks';
import { useRestriction } from '@/lib/permissions';
import { usePersistedState } from '@/lib/use-persisted-state';
import { reportError, sessionActions, useSessionStore } from '@/store';
import { fleetStrings } from './fleet-strings';
import {
  detectLanguage,
  isLanguage,
  languageDirection,
  type Direction,
  type Language,
} from './languages';
import { applyDayjsLocale, english, loadLocale, type Locale } from './locales';
import type { Translate, TranslationData } from './types';

interface Localization {
  language: Language;
  direction: Direction;
  /** Changes the language of this browser. A language set on the account or server wins. */
  setLocalLanguage: (language: Language) => void;
  data: TranslationData;
  t: Translate;
}

/** Exported for tests. Components use `useTranslation` and `useLocalization`. */
export const LocalizationContext = createContext<Localization | null>(null);

export const createTranslate = (data: TranslationData): Translate => {
  const all: TranslationData = { ...fleetStrings, ...english.data, ...data };
  return (key) => all[key] ?? key;
};

/** Shown until the first language file has loaded, which is only noticeable on slow networks. */
interface Props {
  fallback: ReactNode;
  children: ReactNode;
}

export function LocalizationProvider({ fallback, children }: Props) {
  const user = useSessionStore((state) => state.user);
  const serverLanguage = useSessionStore((state) => state.server?.attributes.language);
  const readonly = useRestriction('readonly');

  const [browserLanguage] = useState(() => detectLanguage(navigator.languages));
  const [localLanguage, setLocalLanguage] = usePersistedState<Language>(
    'language',
    browserLanguage,
  );

  const remoteLanguage = user?.attributes.language || serverLanguage;
  const language = isLanguage(remoteLanguage)
    ? remoteLanguage
    : isLanguage(localLanguage)
      ? localLanguage
      : 'en';

  const [loaded, setLoaded] = useState<{ language: Language; locale: Locale } | null>(null);

  useEffect(() => {
    let active = true;
    loadLocale(language)
      .catch((error: unknown) => {
        reportError(error);
        return english;
      })
      .then((locale) => {
        if (active) {
          applyDayjsLocale(locale.dayjsName);
          document.documentElement.lang = language.replace('_', '-');
          document.documentElement.dir = languageDirection(language);
          setLoaded({ language, locale });
        }
      });
    return () => {
      active = false;
    };
  }, [language]);

  // Notifications are written in the account's language, so an account without one gets this one.
  useAsyncTask(
    async ({ signal }) => {
      if (user && !readonly && !user.attributes.language && !serverLanguage) {
        const attributes = { ...user.attributes, language };
        sessionActions.updateUser(await api.update('users', { ...user, attributes }, signal));
      }
    },
    [user, readonly, serverLanguage, language],
  );

  const value = useMemo<Localization | null>(
    () =>
      loaded && {
        language: loaded.language,
        direction: languageDirection(loaded.language),
        setLocalLanguage,
        data: loaded.locale.data,
        t: createTranslate(loaded.locale.data),
      },
    [loaded, setLocalLanguage],
  );

  return value ? <LocalizationContext value={value}>{children}</LocalizationContext> : fallback;
}

export const useLocalization = (): Localization => {
  const context = use(LocalizationContext);
  if (!context) {
    throw new Error('LocalizationProvider is missing');
  }
  return context;
};

/** Returns `t`, which only changes with the language. */
export const useTranslation = (): Translate => useLocalization().t;

/** The keys that pass the test, for lists such as every alarm type. */
export const useTranslationKeys = (predicate: (key: string) => boolean): string[] =>
  Object.keys(useLocalization().data).filter(predicate);
