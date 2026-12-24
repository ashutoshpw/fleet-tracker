// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useMemo } from 'react';
import type { Translate } from '../i18n/types';
import type { AttributeDefinitions } from './types';

export const useDeviceAttributes = (t: Translate): AttributeDefinitions =>
  useMemo(
    () => ({
      fuelCapacity: {
        name: t('attributeFuelCapacity'),
        type: 'number',
        dataType: 'volume',
      },
      'command.sender': {
        name: t('deviceCommandSender'),
        type: 'string',
      },
      'web.reportColor': {
        name: t('attributeWebReportColor'),
        type: 'string',
        dataType: 'color',
      },
      devicePassword: {
        name: t('attributeDevicePassword'),
        type: 'string',
      },
      deviceImage: {
        name: t('attributeDeviceImage'),
        type: 'string',
      },
      deviceIcon: {
        name: t('attributeDeviceIcon'),
        type: 'string',
      },
      'processing.copyAttributes': {
        name: t('attributeProcessingCopyAttributes'),
        type: 'string',
      },
      'decoder.timezone': {
        name: t('sharedTimezone'),
        type: 'string',
      },
      'forward.url': {
        name: t('attributeForwardUrl'),
        type: 'string',
      },
    }),
    [t],
  );
