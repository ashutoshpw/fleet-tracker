import { ApiException, errorText, type Logger, StorageException } from '@fleet/api/jobs';
import { MailException } from '@fleet/api/mail';
import { DeliveryException } from '@fleet/api/notificators';
import { NonRetriableError } from 'inngest';

/** Whether another try cannot help. */
function isPermanent(error: unknown): boolean {
  if (error instanceof DeliveryException) return !error.temporary;
  if (error instanceof MailException) {
    return error.answer !== null && error.answer >= 400 && error.answer < 500 && ![408, 429].includes(error.answer);
  }
  // What is left of these is about the request itself, such as a period that is too long.
  return error instanceof ApiException && !(error instanceof StorageException) && error.status < 500;
}

/**
 * Logs why a message was not sent, like Traccar, and tells Inngest whether to try again. Inngest keeps what is thrown,
 * so that is only the text that is fit for a log.
 */
export async function attempt(
  logger: Logger, failure: string, fields: Record<string, string | number>, work: () => Promise<void>,
): Promise<void> {
  try {
    await work();
  } catch (error) {
    const permanent = isPermanent(error);
    const text = errorText(error);
    logger.warn(failure, { ...fields, permanent, error: text });
    throw permanent ? new NonRetriableError(text) : new Error(text);
  } finally {
    await logger.flush();
  }
}
