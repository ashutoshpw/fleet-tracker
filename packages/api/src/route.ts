import type { RequestContext } from './context';

export type Method = 'GET' | 'POST' | 'PUT' | 'DELETE';

/** One operation of the API. Paths are Hono patterns below /api. */
export interface Route {
  method: Method;
  path: string;
  /** Works without a signed-in user. */
  public?: boolean;
  /** Media type of successful answers, compared with the Accept header. Defaults to JSON; null skips the check. */
  produces?: string | null;
  /** Type of the text of an error. Defaults to what the route produces. */
  errorType?: string;
  /** Accepted media types of the request body. Defaults to JSON. */
  consumes?: readonly string[];
  handle(context: RequestContext): Promise<Response>;
}

export const JSON_TYPE = 'application/json';
export const FORM_TYPE = 'application/x-www-form-urlencoded';
export const TEXT_TYPE = 'text/plain';

function matches(range: string, type: string): boolean {
  if (range === '*/*' || range === '*') return true;
  const [rangeMain, rangeSub] = range.split('/');
  const [main, sub] = type.split('/');
  return rangeMain === main && (rangeSub === '*' || rangeSub === sub);
}

/** Whether an Accept header allows a media type. */
export function accepts(header: string | null, type: string): boolean {
  if (!header) return true;
  return header.split(',').some((part) => {
    const [range = '', ...parameters] = part.split(';').map((item) => item.trim());
    return matches(range.toLowerCase(), type) && !parameters.some((parameter) => /^q=0(\.0*)?$/.test(parameter));
  });
}

/** Whether a request's Content-Type is one that the route reads. A request without one passes, as in Jersey. */
export function consumes(header: string | null, types: readonly string[]): boolean {
  if (!header) return true;
  const type = header.split(';')[0]!.trim().toLowerCase();
  return types.some((range) => matches(range, type));
}
