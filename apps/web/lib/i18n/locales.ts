// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import dayjs from 'dayjs';
import 'dayjs/locale/en';
import en from './l10n/en.json';
import type { Language } from './languages';
import type { TranslationData } from './types';

export interface Locale {
  data: TranslationData;
  dayjsName: string;
}

type Loader = () => Promise<{ default: TranslationData }>;
type DayjsLoader = () => Promise<{ default: ILocale }>;

/** Each language is a file of its own, so that a browser only loads the one it needs. */
const loaders: Record<Exclude<Language, 'en'>, [Loader, DayjsLoader]> = {
  af: [() => import('./l10n/af.json'), () => import('dayjs/locale/af')],
  ar: [() => import('./l10n/ar.json'), () => import('dayjs/locale/ar')],
  az: [() => import('./l10n/az.json'), () => import('dayjs/locale/az')],
  bg: [() => import('./l10n/bg.json'), () => import('dayjs/locale/bg')],
  bn: [() => import('./l10n/bn.json'), () => import('dayjs/locale/bn')],
  ca: [() => import('./l10n/ca.json'), () => import('dayjs/locale/ca')],
  cs: [() => import('./l10n/cs.json'), () => import('dayjs/locale/cs')],
  da: [() => import('./l10n/da.json'), () => import('dayjs/locale/da')],
  de: [() => import('./l10n/de.json'), () => import('dayjs/locale/de')],
  el: [() => import('./l10n/el.json'), () => import('dayjs/locale/el')],
  es: [() => import('./l10n/es.json'), () => import('dayjs/locale/es')],
  et: [() => import('./l10n/et.json'), () => import('dayjs/locale/et')],
  fa: [() => import('./l10n/fa.json'), () => import('dayjs/locale/fa')],
  fi: [() => import('./l10n/fi.json'), () => import('dayjs/locale/fi')],
  fr: [() => import('./l10n/fr.json'), () => import('dayjs/locale/fr')],
  gl: [() => import('./l10n/gl.json'), () => import('dayjs/locale/gl')],
  he: [() => import('./l10n/he.json'), () => import('dayjs/locale/he')],
  hi: [() => import('./l10n/hi.json'), () => import('dayjs/locale/hi')],
  hr: [() => import('./l10n/hr.json'), () => import('dayjs/locale/hr')],
  hu: [() => import('./l10n/hu.json'), () => import('dayjs/locale/hu')],
  hy: [() => import('./l10n/hy.json'), () => import('dayjs/locale/hy-am')],
  id: [() => import('./l10n/id.json'), () => import('dayjs/locale/id')],
  it: [() => import('./l10n/it.json'), () => import('dayjs/locale/it')],
  ja: [() => import('./l10n/ja.json'), () => import('dayjs/locale/ja')],
  ka: [() => import('./l10n/ka.json'), () => import('dayjs/locale/ka')],
  kk: [() => import('./l10n/kk.json'), () => import('dayjs/locale/kk')],
  km: [() => import('./l10n/km.json'), () => import('dayjs/locale/km')],
  ko: [() => import('./l10n/ko.json'), () => import('dayjs/locale/ko')],
  lo: [() => import('./l10n/lo.json'), () => import('dayjs/locale/lo')],
  lt: [() => import('./l10n/lt.json'), () => import('dayjs/locale/lt')],
  lv: [() => import('./l10n/lv.json'), () => import('dayjs/locale/lv')],
  mk: [() => import('./l10n/mk.json'), () => import('dayjs/locale/mk')],
  ml: [() => import('./l10n/ml.json'), () => import('dayjs/locale/ml')],
  mn: [() => import('./l10n/mn.json'), () => import('dayjs/locale/mn')],
  ms: [() => import('./l10n/ms.json'), () => import('dayjs/locale/ms')],
  nb: [() => import('./l10n/nb.json'), () => import('dayjs/locale/nb')],
  ne: [() => import('./l10n/ne.json'), () => import('dayjs/locale/ne')],
  nl: [() => import('./l10n/nl.json'), () => import('dayjs/locale/nl')],
  nn: [() => import('./l10n/nn.json'), () => import('dayjs/locale/nn')],
  pl: [() => import('./l10n/pl.json'), () => import('dayjs/locale/pl')],
  pt: [() => import('./l10n/pt.json'), () => import('dayjs/locale/pt')],
  pt_BR: [() => import('./l10n/pt_BR.json'), () => import('dayjs/locale/pt-br')],
  ro: [() => import('./l10n/ro.json'), () => import('dayjs/locale/ro')],
  ru: [() => import('./l10n/ru.json'), () => import('dayjs/locale/ru')],
  si: [() => import('./l10n/si.json'), () => import('dayjs/locale/si')],
  sk: [() => import('./l10n/sk.json'), () => import('dayjs/locale/sk')],
  sl: [() => import('./l10n/sl.json'), () => import('dayjs/locale/sl')],
  sq: [() => import('./l10n/sq.json'), () => import('dayjs/locale/sq')],
  sr: [() => import('./l10n/sr.json'), () => import('dayjs/locale/sr')],
  sv: [() => import('./l10n/sv.json'), () => import('dayjs/locale/sv')],
  sw: [() => import('./l10n/sw.json'), () => import('dayjs/locale/sw')],
  ta: [() => import('./l10n/ta.json'), () => import('dayjs/locale/ta')],
  th: [() => import('./l10n/th.json'), () => import('dayjs/locale/th')],
  tk: [() => import('./l10n/tk.json'), () => import('dayjs/locale/tk')],
  tr: [() => import('./l10n/tr.json'), () => import('dayjs/locale/tr')],
  uk: [() => import('./l10n/uk.json'), () => import('dayjs/locale/uk')],
  uz: [() => import('./l10n/uz.json'), () => import('dayjs/locale/uz')],
  vi: [() => import('./l10n/vi.json'), () => import('dayjs/locale/vi')],
  zh: [() => import('./l10n/zh.json'), () => import('dayjs/locale/zh')],
  zh_TW: [() => import('./l10n/zh_TW.json'), () => import('dayjs/locale/zh-tw')],
};

export const english: Locale = { data: en, dayjsName: 'en' };

const cache = new Map<Language, Promise<Locale>>([['en', Promise.resolve(english)]]);

export const loadLocale = (language: Language): Promise<Locale> => {
  const cached = cache.get(language);
  if (cached || language === 'en') {
    return cached ?? Promise.resolve(english);
  }
  const [loadData, loadDayjs] = loaders[language];
  const locale = Promise.all([loadData(), loadDayjs()]).then(([data, dayjsLocale]) => ({
    data: data.default,
    dayjsName: dayjsLocale.default.name,
  }));
  // A failed download must not be remembered, or the language could never be chosen again.
  locale.catch(() => cache.delete(language));
  cache.set(language, locale);
  return locale;
};

export const applyDayjsLocale = (name: string): void => {
  dayjs.locale(name);
};
