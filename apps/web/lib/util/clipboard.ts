import type { Translate } from '@/lib/i18n/types';
import { messagesActions } from '@/store/messages';

/** Copies text and says so. Browsers only allow it on a secure page. */
export const copyText = async (text: string, t: Translate): Promise<void> => {
  await navigator.clipboard.writeText(text);
  messagesActions.push({ message: t('fleetCopied'), severity: 'success' });
};
