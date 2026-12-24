import type en from './l10n/en.json';
import type { fleetStrings } from './fleet-strings';

export type TranslationKey = keyof typeof en | keyof typeof fleetStrings;

/**
 * Returns the text for a key in the current language. It takes any string, because many keys are
 * put together from values that the server sends, such as `event` + `deviceOnline`. Editors still
 * suggest the known keys. An unknown key comes back as it is.
 */
export type Translate = (key: TranslationKey | (string & {})) => string;

export type TranslationData = Record<string, string>;
