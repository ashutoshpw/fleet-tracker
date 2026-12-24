// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
export type Direction = 'ltr' | 'rtl';

/** Languages by code, with their own names. The code is the name of the file in l10n/. */
export const languages = {
  af: 'Afrikaans',
  ar: 'العربية',
  az: 'Azərbaycanca',
  bg: 'Български',
  bn: 'বাংলা',
  ca: 'Català',
  cs: 'Čeština',
  de: 'Deutsch',
  da: 'Dansk',
  el: 'Ελληνικά',
  en: 'English',
  es: 'Español',
  et: 'Eesti',
  fa: 'فارسی',
  fi: 'Suomi',
  fr: 'Français',
  gl: 'Galego',
  he: 'עברית',
  hi: 'हिन्दी',
  hr: 'Hrvatski',
  hu: 'Magyar',
  hy: 'Հայերեն',
  id: 'Bahasa Indonesia',
  it: 'Italiano',
  ja: '日本語',
  ka: 'ქართული',
  kk: 'Қазақша',
  ko: '한국어',
  km: 'ភាសាខ្មែរ',
  lo: 'ລາວ',
  lt: 'Lietuvių',
  lv: 'Latviešu',
  mk: 'Mакедонски',
  ml: 'മലയാളം',
  mn: 'Монгол хэл',
  ms: 'بهاس ملايو',
  nb: 'Norsk bokmål',
  ne: 'नेपाली',
  nl: 'Nederlands',
  nn: 'Norsk nynorsk',
  pl: 'Polski',
  pt: 'Português',
  pt_BR: 'Português (Brasil)',
  ro: 'Română',
  ru: 'Русский',
  si: 'සිංහල',
  sk: 'Slovenčina',
  sl: 'Slovenščina',
  sq: 'Shqipëria',
  sr: 'Srpski',
  sv: 'Svenska',
  sw: 'Kiswahili',
  ta: 'தமிழ்',
  th: 'ไทย',
  tk: 'Türkmençe',
  tr: 'Türkçe',
  uk: 'Українська',
  uz: 'Oʻzbekcha',
  vi: 'Tiếng Việt',
  zh: '中文',
  zh_TW: '中文 (Taiwan)',
} as const;

export type Language = keyof typeof languages;

export const isLanguage = (value: unknown): value is Language =>
  typeof value === 'string' && Object.hasOwn(languages, value);

export const languageDirection = (language: Language): Direction =>
  /^(ar|he|fa)$/.test(language) ? 'rtl' : 'ltr';

/** The first of the browser's languages that has a translation, else English. */
export const detectLanguage = (preferred: readonly string[]): Language => {
  for (const tag of preferred) {
    const code = tag.replace('-', '_');
    if (isLanguage(code)) {
      return code;
    }
    const base = code.split('_')[0];
    if (isLanguage(base)) {
      return base;
    }
  }
  return 'en';
};
