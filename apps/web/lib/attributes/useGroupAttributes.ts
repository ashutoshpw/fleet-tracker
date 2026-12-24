// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useMemo } from 'react';
import type { Translate } from '../i18n/types';
import type { AttributeDefinitions } from './types';

export const useGroupAttributes = (t: Translate): AttributeDefinitions =>
  useMemo(
    () => ({
      'processing.copyAttributes': {
        name: t('attributeProcessingCopyAttributes'),
        type: 'string',
      },
      'decoder.timezone': {
        name: t('sharedTimezone'),
        type: 'string',
      },
    }),
    [t],
  );
