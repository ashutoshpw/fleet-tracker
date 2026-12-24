// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useTranslation, useTranslationKeys } from '@/lib/i18n/provider';
import { unprefixString } from '@/lib/util/string-utils';

export interface AlarmOption {
  key: string;
  name: string;
}

const isAlarm = (key: string) => key.startsWith('alarm');

/** Every alarm type that there is a name for, for `SelectField`. */
export const useAlarmOptions = (): AlarmOption[] => {
  const t = useTranslation();
  return useTranslationKeys(isAlarm).map((key) => ({
    key: unprefixString('alarm', key),
    name: t(key),
  }));
};
