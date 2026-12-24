import { type Config, Keys } from '../config/index';
import { DeliveryException } from './delivery';

export interface HttpAnswer {
  status: number;
  text: string;
}

const MAX_TEXT = 2000;

export interface PostOptions {
  headers?: Record<string, string>;
  body: string;
  /** An HTTP proxy, with user and password in the address when it needs them. */
  proxy?: string;
}

async function fetchThrough(proxy: string, url: string, init: RequestInit): Promise<Response> {
  if (process.versions.bun) {
    return fetch(url, { ...init, proxy } as RequestInit);
  }
  const { ProxyAgent, fetch: proxyFetch } = await import('undici');
  return await proxyFetch(url, { ...init, dispatcher: new ProxyAgent(proxy) } as object) as unknown as Response;
}

/**
 * Sends a request and returns the answer, whatever its status. The address may hold a secret, so
 * errors name only the host.
 */
export async function post(config: Config, url: string, { headers, body, proxy }: PostOptions): Promise<HttpAnswer> {
  const timeout = config.number(Keys.CLIENT_CONNECT_TIMEOUT) + config.number(Keys.CLIENT_READ_TIMEOUT);
  const init: RequestInit = {
    method: 'POST', headers, body, signal: timeout > 0 ? AbortSignal.timeout(timeout) : undefined,
  };
  try {
    const response = await (proxy ? fetchThrough(proxy, url, init) : fetch(url, init));
    return { status: response.status, text: (await response.text()).slice(0, MAX_TEXT * 50) };
  } catch {
    throw new DeliveryException(
      `Could not connect to ${URL.parse(url)?.host ?? 'the service'}`, true, 'jakarta.ws.rs.ProcessingException');
  }
}

export const isTemporary = (status: number): boolean => status === 408 || status === 429 || status >= 500;

/** Turns an answer that is not a success into an error with its text. */
export function checkAnswer({ status, text }: HttpAnswer): void {
  if (status >= 200 && status < 300) return;
  throw new DeliveryException(text.slice(0, MAX_TEXT) || `HTTP ${status}`, isTemporary(status));
}

export async function postJson(
  config: Config, url: string, value: unknown, options: Omit<PostOptions, 'body'> = {},
): Promise<HttpAnswer> {
  const answer = await post(config, url, {
    ...options, headers: { 'Content-Type': 'application/json', ...options.headers }, body: JSON.stringify(value),
  });
  checkAnswer(answer);
  return answer;
}
