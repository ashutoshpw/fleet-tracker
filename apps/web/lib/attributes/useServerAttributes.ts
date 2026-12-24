// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useMemo } from 'react';
import type { Translate } from '../i18n/types';
import type { AttributeDefinitions } from './types';

export const useServerAttributes = (t: Translate): AttributeDefinitions =>
  useMemo(
    () => ({
      support: {
        name: t('settingsSupport'),
        type: 'string',
      },
      title: {
        name: t('serverName'),
        type: 'string',
      },
      description: {
        name: t('serverDescription'),
        type: 'string',
      },
      logo: {
        name: t('serverLogo'),
        type: 'string',
      },
      logoInverted: {
        name: t('serverLogoInverted'),
        type: 'string',
      },
      colorPrimary: {
        name: t('serverColorPrimary'),
        type: 'string',
        dataType: 'color',
      },
      colorSecondary: {
        name: t('serverColorSecondary'),
        type: 'string',
        dataType: 'color',
      },
      disableChange: {
        name: t('serverChangeDisable'),
        type: 'boolean',
      },
      termsUrl: {
        name: t('userTerms'),
        type: 'string',
      },
      privacyUrl: {
        name: t('userPrivacy'),
        type: 'string',
      },
      totpEnable: {
        name: t('settingsTotpEnable'),
        type: 'boolean',
      },
      totpForce: {
        name: t('settingsTotpForce'),
        type: 'boolean',
      },
      serviceWorkerUpdateInterval: {
        name: t('settingsServiceWorkerUpdateInterval'),
        type: 'number',
      },
      'ui.disableLoginLanguage': {
        name: t('attributeUiDisableLoginLanguage'),
        type: 'boolean',
      },
      disableShare: {
        name: t('serverDisableShare'),
        type: 'boolean',
      },
    }),
    [t],
  );
