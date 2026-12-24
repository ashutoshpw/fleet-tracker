import { expect, test } from 'bun:test';

type Handler = (event: Record<string, unknown>) => void;

/** Runs the worker's file with a made-up browser around it. */
const startWorker = async (network: (url: string) => Promise<Response>) => {
  const code = await Bun.file(new URL('../../public/service-worker.js', import.meta.url)).text();
  const handlers: Record<string, Handler> = {};
  const stored = new Map<string, Response>([['/offline.html', new Response('offline')]]);
  const keyOf = (request: string | Request) =>
    typeof request === 'string' ? request : new URL(request.url).pathname;
  const cache = {
    add: async () => undefined,
    put: async (request: Request, response: Response) => stored.set(keyOf(request), response),
  };
  const deleted: string[] = [];
  const caches = {
    open: async () => cache,
    match: async (request: string | Request) => stored.get(keyOf(request))?.clone(),
    keys: async () => ['fleet-old', 'fleet-new', 'other'],
    delete: async (name: string) => deleted.push(name),
  };
  const self = {
    FLEET_VERSION: 'new',
    location: { origin: 'https://fleet.test' },
    clients: { claim: async () => undefined },
    addEventListener: (type: string, handler: Handler) => {
      handlers[type] = handler;
    },
  };
  new Function('self', 'caches', 'fetch', code)(self, caches, (request: Request) =>
    network(request.url),
  );
  /** Undefined when the worker leaves the request to the browser. */
  const ask = async (path: string, mode = 'cors', method = 'GET') => {
    let answer: Promise<Response> | undefined;
    handlers.fetch?.({
      request: { url: new URL(path, 'https://fleet.test').href, mode, method },
      respondWith: (response: Promise<Response>) => {
        answer = response;
      },
    });
    return (await answer)?.text();
  };
  const activate = async () => {
    let done: unknown;
    handlers.activate?.({ waitUntil: (work: unknown) => (done = work) });
    await done;
    return deleted;
  };
  return { ask, activate };
};

test('the service worker never touches the API or other sites', async () => {
  const { ask } = await startWorker(async () => new Response('live'));
  expect(await ask('/api/devices')).toBeUndefined();
  expect(await ask('/api/positions/kml', 'navigate')).toBeUndefined();
  expect(await ask('/settings/device', 'cors', 'POST')).toBeUndefined();
  expect(await ask('https://tiles.example.com/1/2/3.png')).toBeUndefined();
});

test('pages come from the network, and the offline page stands in for them', async () => {
  let online = true;
  const { ask } = await startWorker(async () => {
    if (!online) {
      throw new TypeError('Failed to fetch');
    }
    return new Response('page');
  });
  expect(await ask('/', 'navigate')).toBe('page');
  online = false;
  expect(await ask('/', 'navigate')).toBe('offline');
});

test('files of the build are loaded once, and those of older builds removed', async () => {
  let count = 0;
  const { ask, activate } = await startWorker(async () => new Response(`file ${(count += 1)}`));
  expect(await ask('/_next/static/a.js')).toBe('file 1');
  expect(await ask('/_next/static/a.js')).toBe('file 1');
  expect(await activate()).toEqual(['fleet-old']);
});
