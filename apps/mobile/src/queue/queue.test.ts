import { describe, expect, test } from 'bun:test';

import type { Fix } from '../protocol/osmand';
import { flushOnce, flushQueue, type FixQueue, type QueuedFix } from './queue';

function memoryQueue(): FixQueue & { items: QueuedFix[] } {
  let nextId = 1;
  const items: QueuedFix[] = [];
  return {
    items,
    async push(fix) {
      items.push({ id: nextId++, fix });
    },
    async oldest(limit) {
      return items.slice(0, limit);
    },
    async remove(id) {
      const i = items.findIndex((item) => item.id === id);
      if (i >= 0) items.splice(i, 1);
    },
    async count() {
      return items.length;
    },
    async trim(max) {
      const drop = Math.max(0, items.length - max);
      items.splice(0, drop);
      return drop;
    },
  };
}

const fixAt = (seconds: number): Fix => ({
  latitude: 1,
  longitude: 2,
  timestamp: seconds * 1000,
  speed: null,
  bearing: null,
  altitude: null,
  accuracy: null,
  battery: null,
  charging: null,
});

const tsOf = (url: string) => new URL(url).searchParams.get('timestamp');

describe('flushQueue', () => {
  test('sends oldest first and empties the queue', async () => {
    const queue = memoryQueue();
    for (const s of [100, 200, 300]) await queue.push(fixAt(s));
    const urls: string[] = [];
    const result = await flushQueue(queue, {
      serverUrl: 'https://s.example/',
      deviceId: '7',
      fetch: async (url) => {
        urls.push(url);
        return { status: 200 };
      },
    });
    expect(result).toEqual({ sent: 3, outcome: { kind: 'ok' } });
    expect(urls.map(tsOf)).toEqual(['100', '200', '300']);
    expect(await queue.count()).toBe(0);
  });

  test('keeps the point and stops on an unknown device (HTTP 400)', async () => {
    const queue = memoryQueue();
    await queue.push(fixAt(1));
    await queue.push(fixAt(2));
    let calls = 0;
    const result = await flushQueue(queue, {
      serverUrl: 'https://s.example/',
      deviceId: '7',
      fetch: async () => {
        calls += 1;
        return { status: 400 };
      },
    });
    expect(result.outcome).toEqual({ kind: 'unknown-device', status: 400 });
    expect(calls).toBe(1);
    expect(await queue.count()).toBe(2);
  });

  test('keeps the rest of the queue after a network error', async () => {
    const queue = memoryQueue();
    for (const s of [1, 2, 3]) await queue.push(fixAt(s));
    let calls = 0;
    const result = await flushQueue(queue, {
      serverUrl: 'https://s.example/',
      deviceId: '7',
      fetch: async () => {
        calls += 1;
        if (calls === 2) throw new Error('offline');
        return { status: 200 };
      },
    });
    expect(result).toEqual({ sent: 1, outcome: { kind: 'network-error', message: 'offline' } });
    expect(queue.items.map((i) => i.fix.timestamp)).toEqual([2000, 3000]);
  });

  test('times out a hanging request', async () => {
    const queue = memoryQueue();
    await queue.push(fixAt(1));
    const result = await flushQueue(queue, {
      serverUrl: 'https://s.example/',
      deviceId: '7',
      timeoutMs: 20,
      fetch: (_url, init) =>
        new Promise((_resolve, reject) => {
          init.signal.addEventListener('abort', () => reject(new Error('aborted')));
        }),
    });
    expect(result.outcome).toEqual({ kind: 'network-error', message: 'timed out' });
    expect(await queue.count()).toBe(1);
  });

  test('returns a null outcome for an empty queue', async () => {
    const result = await flushQueue(memoryQueue(), {
      serverUrl: 'https://s.example/',
      deviceId: '7',
      fetch: async () => ({ status: 200 }),
    });
    expect(result).toEqual({ sent: 0, outcome: null });
  });

  test('respects maxSends', async () => {
    const queue = memoryQueue();
    for (let s = 1; s <= 10; s++) await queue.push(fixAt(s));
    const result = await flushQueue(queue, {
      serverUrl: 'https://s.example/',
      deviceId: '7',
      maxSends: 4,
      fetch: async () => ({ status: 200 }),
    });
    expect(result.sent).toBe(4);
    expect(await queue.count()).toBe(6);
  });

  test('concurrent flushOnce calls share one run', async () => {
    const queue = memoryQueue();
    for (const s of [1, 2]) await queue.push(fixAt(s));
    let calls = 0;
    const options = {
      serverUrl: 'https://s.example/',
      deviceId: '7',
      fetch: async () => {
        calls += 1;
        return { status: 200 };
      },
    };
    const [a, b] = await Promise.all([flushOnce(queue, options), flushOnce(queue, options)]);
    expect(a).toBe(b);
    expect(calls).toBe(2);
  });
});

describe('trim', () => {
  test('drops the oldest above the cap', async () => {
    const queue = memoryQueue();
    for (let s = 1; s <= 5; s++) await queue.push(fixAt(s));
    expect(await queue.trim(3)).toBe(2);
    expect(queue.items.map((i) => i.fix.timestamp)).toEqual([3000, 4000, 5000]);
  });
});
