import { afterEach } from 'bun:test';

interface Call {
  method: string;
  /** Without /api/, with the query. */
  path: string;
  body: unknown;
}
type Answer = unknown | ((call: Call) => unknown);

const realFetch = globalThis.fetch;

afterEach(() => {
  globalThis.fetch = realFetch;
});

/** Answers requests from a table such as `{ 'GET groups': [] }`. Anything else gets a 404. */
export const fakeApi = (answers: Record<string, Answer>): Call[] => {
  const calls: Call[] = [];
  globalThis.fetch = (async (input: string, init: RequestInit = {}) => {
    const method = init.method ?? 'GET';
    const path = input.replace(/^\/api\//, '');
    const { body } = init;
    const call = {
      method,
      path,
      body:
        typeof body === 'string'
          ? JSON.parse(body)
          : body instanceof URLSearchParams
            ? Object.fromEntries(body)
            : body,
    };
    calls.push(call);
    const key = [`${method} ${path}`, `${method} ${path.split('?')[0]}`].find(
      (it) => it in answers,
    );
    if (!key) {
      return new Response('Not found', { status: 404 });
    }
    const answer = answers[key];
    const result = typeof answer === 'function' ? answer(call) : answer;
    return result instanceof Response ? result : Response.json(result);
  }) as typeof fetch;
  return calls;
};
