import { type Config, Keys } from '../config/index';
import { ApiException } from '../errors';
import type { Logger } from '../logger';

export interface MailAttachment {
  filename: string;
  content: Uint8Array;
}

export interface MailMessage {
  to: string;
  subject: string;
  html: string;
  text?: string;
  attachments?: readonly MailAttachment[];
}

export interface Mailer {
  /** False for the stand-in; shown to clients as emailEnabled. */
  readonly enabled: boolean;
  /** Resolves when the provider accepted the message, and rejects with a MailException otherwise. */
  send(message: MailMessage): Promise<void>;
}

export class MailException extends ApiException {
  constructor(
    message: string,
    /** HTTP status of the mail service, or null when it did not answer. */
    readonly answer: number | null = null,
  ) {
    super('jakarta.mail.MessagingException', message);
  }
}

const DEFAULT_URL = 'https://zsend.dev/api/v1/emails';

export class ZsendMailer implements Mailer {
  readonly enabled = true;

  constructor(private readonly options: { apiKey: string; from: string; url?: string }) {}

  async send(message: MailMessage): Promise<void> {
    let response: Response;
    try {
      response = await fetch(this.options.url ?? DEFAULT_URL, {
        method: 'POST',
        headers: { Authorization: `Bearer ${this.options.apiKey}`, 'Content-Type': 'application/json' },
        body: JSON.stringify({
          from: this.options.from,
          to: message.to,
          subject: message.subject,
          html: message.html,
          text: message.text,
          attachments: message.attachments?.map(({ filename, content }) => ({
            filename, content: Buffer.from(content).toString('base64'),
          })),
        }),
        signal: AbortSignal.timeout(15_000),
      });
    } catch {
      throw new MailException('Could not connect to the mail service');
    }
    if (!response.ok) {
      throw new MailException(`Mail service answered ${response.status}`, response.status);
    }
  }
}

/** Stands in when no mail service is set up. It logs that a message was dropped, without its text. */
export class LogMailer implements Mailer {
  readonly enabled = false;

  constructor(private readonly logger: Logger) {}

  async send(message: MailMessage): Promise<void> {
    this.logger.warn('Mail not sent, ZSEND_API_KEY or MAIL_SMTP_FROM is not set', { subject: message.subject });
  }
}

/** Mail through zsend.dev when ZSEND_API_KEY and MAIL_SMTP_FROM are set. */
export function createMailer(config: Config, logger: Logger): Mailer {
  const apiKey = config.env('ZSEND_API_KEY');
  const address = config.string(Keys.MAIL_SMTP_FROM);
  if (!apiKey || !address) {
    return new LogMailer(logger);
  }
  const name = config.string(Keys.MAIL_SMTP_FROM_NAME);
  return new ZsendMailer({ apiKey, from: name ? `${name} <${address}>` : address, url: config.env('ZSEND_URL') });
}
