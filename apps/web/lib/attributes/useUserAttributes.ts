// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useMemo } from 'react';
import type { Translate } from '../i18n/types';
import type { AttributeDefinitions } from './types';

export const useUserAttributes = (t: Translate): AttributeDefinitions =>
  useMemo(
    () => ({
      telegramChatId: {
        name: t('attributeTelegramChatId'),
        type: 'string',
      },
      'notificator.telegram.sendLocation': {
        name: t('attributeTelegramSendLocation'),
        type: 'boolean',
      },
      pushoverUserKey: {
        name: t('attributePushoverUserKey'),
        type: 'string',
      },
      pushoverDeviceNames: {
        name: t('attributePushoverDeviceNames'),
        type: 'string',
      },
      'mail.smtp.host': {
        name: t('attributeMailSmtpHost'),
        type: 'string',
      },
      'mail.smtp.port': {
        name: t('attributeMailSmtpPort'),
        type: 'number',
      },
      'mail.smtp.starttls.enable': {
        name: t('attributeMailSmtpStarttlsEnable'),
        type: 'boolean',
      },
      'mail.smtp.starttls.required': {
        name: t('attributeMailSmtpStarttlsRequired'),
        type: 'boolean',
      },
      'mail.smtp.ssl.enable': {
        name: t('attributeMailSmtpSslEnable'),
        type: 'boolean',
      },
      'mail.smtp.ssl.trust': {
        name: t('attributeMailSmtpSslTrust'),
        type: 'string',
      },
      'mail.smtp.ssl.protocols': {
        name: t('attributeMailSmtpSslProtocols'),
        type: 'string',
      },
      'mail.smtp.from': {
        name: t('attributeMailSmtpFrom'),
        type: 'string',
      },
      'mail.smtp.auth': {
        name: t('attributeMailSmtpAuth'),
        type: 'boolean',
      },
      'mail.smtp.username': {
        name: t('attributeMailSmtpUsername'),
        type: 'string',
      },
      'mail.smtp.password': {
        name: t('attributeMailSmtpPassword'),
        type: 'string',
      },
      termsAccepted: {
        name: t('userTermsAccepted'),
        type: 'boolean',
      },
      billingLink: {
        name: t('userBilling'),
        type: 'string',
      },
      'openid.clients': {
        name: t('attributeOpenIdClients'),
        type: 'string',
      },
    }),
    [t],
  );
