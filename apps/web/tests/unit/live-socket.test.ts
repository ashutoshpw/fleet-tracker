import { afterEach, expect, test } from 'bun:test';
import { LiveSocket } from '@/lib/live-socket';
import type { SocketMessage } from '@/lib/types';

type Handlers = ConstructorParameters<typeof LiveSocket>[0];

let cleanups: (() => void)[] = [];
afterEach(() => {
  cleanups.forEach((it) => it());
  cleanups = [];
});

/** A real socket server that writes down what happens. */
const startServer = () => {
  const log: string[] = [];
  const sockets = new Set<Bun.ServerWebSocket<unknown>>();
  const server = Bun.serve({
    port: 0,
    fetch: (request, self) =>
      self.upgrade(request, { data: undefined }) ? undefined : new Response(null, { status: 400 }),
    websocket: {
      open: (socket) => {
        sockets.add(socket);
        log.push('open');
      },
      message: (_, message) => {
        log.push(String(message));
      },
      close: (socket, code) => {
        sockets.delete(socket);
        log.push(`close ${code}`);
      },
    },
  });
  cleanups.push(() => void server.stop(true));
  return { log, sockets, url: `ws://localhost:${server.port}/` };
};

const connect = (handlers: Partial<Handlers> & Pick<Handlers, 'resolveTarget'>, delays = [20]) => {
  const socket = new LiveSocket(
    { onOpen: () => undefined, onLost: () => undefined, onMessage: () => undefined, ...handlers },
    delays,
  );
  cleanups.push(() => socket.stop());
  socket.connect();
  return socket;
};

const until = async (condition: () => boolean) => {
  const deadline = Date.now() + 2000;
  while (!condition()) {
    if (Date.now() > deadline) {
      throw new Error('Timed out');
    }
    await Bun.sleep(5);
  }
};

test('delivers messages and tells the server about logs', async () => {
  const { log, sockets, url } = startServer();
  const messages: SocketMessage[] = [];
  const socket = connect({
    resolveTarget: async () => ({ url }),
    onMessage: (message) => messages.push(message),
  });
  await until(() => log.length === 2);
  socket.setIncludeLogs(true);
  sockets.forEach((it) => it.send('{"positions":[]}'));
  await until(() => messages.length === 1 && log.length === 3);
  expect(log).toEqual(['open', '{"logs":false}', '{"logs":true}']);
  expect(messages).toEqual([{ positions: [] }]);
});

test('reconnects after the connection is lost, but not after it was stopped', async () => {
  const { log, sockets, url } = startServer();
  let lost = 0;
  const socket = connect({ resolveTarget: async () => ({ url }), onLost: () => (lost += 1) });
  await until(() => sockets.size === 1);
  sockets.forEach((it) => it.close());
  await until(() => log.filter((it) => it === 'open').length === 2);
  expect(lost).toBe(1);
  socket.stop();
  await until(() => log.at(-1) === 'close 4000');
  await Bun.sleep(60);
  expect(log.filter((it) => it === 'open')).toHaveLength(2);
  expect(lost).toBe(1);
});

test('tries again when no address or token can be had', async () => {
  const { sockets, url } = startServer();
  let attempts = 0;
  connect({
    resolveTarget: async () => {
      attempts += 1;
      if (attempts < 3) {
        throw new Error('offline');
      }
      return { url };
    },
  });
  await until(() => sockets.size === 1);
  expect(attempts).toBe(3);
});

test('opens a new connection before it closes the one whose token runs out', async () => {
  const { log, url } = startServer();
  let lost = 0;
  let targets = 0;
  connect({
    resolveTarget: async () => {
      targets += 1;
      return targets === 1 ? { url, renewAfter: 30 } : { url };
    },
    onLost: () => (lost += 1),
  });
  await until(() => log.includes('close 4000'));
  expect(log.filter((it) => !it.startsWith('{'))).toEqual(['open', 'open', 'close 4000']);
  expect(lost).toBe(0);
});
