import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const ORIGIN = 'https://app.test';
const here = (p: string) => new URL(p, import.meta.url);

type Listener = (event: Record<string, unknown>) => void;

const memoryCaches = () => {
  const stores = new Map<string, Map<string, Response>>();
  const keyOf = (key: string | { url: string }) => typeof key === 'string' ? key : new URL(key.url).pathname;
  const open = async (name: string) => {
    if (!stores.has(name)) stores.set(name, new Map());
    const store = stores.get(name)!;
    return {
      put: async (key: string | { url: string }, res: Response) => { store.set(keyOf(key), res); },
      match: async (key: string | { url: string }) => store.get(keyOf(key)),
    };
  };
  return {
    stores,
    open,
    match: async (key: string | { url: string }) => {
      for (const store of stores.values()) {
        const hit = store.get(keyOf(key));
        if (hit) return hit;
      }
      return undefined;
    },
    keys: async () => [...stores.keys()],
    delete: async (name: string) => stores.delete(name),
  };
};

type FakeClient = {
  id: string;
  url: string;
  navigated: string[];
  notices: unknown[];
  postMessage: (data: unknown, transfer?: MessagePort[]) => void;
  navigate: (url: string) => Promise<FakeClient>;
};

let clientSeq = 0;
const fakeClient = (opts: { url?: string; reply?: { build: string; unsaved: boolean } | null; delayMs?: number }): FakeClient => {
  const client: FakeClient = {
    id: `client-${++clientSeq}`,
    url: opts.url ?? `${ORIGIN}/`,
    navigated: [],
    notices: [],
    postMessage: (data, transfer) => {
      const msg = data as { type?: string };
      if (msg.type === 'sw-refresh') client.notices.push(data);
      if (msg.type === 'sw-hello' && transfer?.[0]) {
        const port = transfer[0];
        const send = () => {
          if (opts.reply) port.postMessage(opts.reply);
          port.close();
        };
        if (opts.delayMs) setTimeout(send, opts.delayMs);
        else send();
      }
    },
    navigate: async (url) => { client.navigated.push(url); return client; },
  };
  return client;
};

const loadWorker = (source: string, fetchImpl: typeof fetch, windows: FakeClient[] = []) => {
  const listeners = new Map<string, Listener>();
  const caches = memoryCaches();
  const state = { skipped: false, claimed: false };
  const sandbox: Record<string, unknown> = {
    URL,
    Response,
    TypeError,
    Promise,
    MessageChannel,
    setTimeout,
    clearTimeout,
    caches,
    fetch: fetchImpl,
    location: { origin: ORIGIN },
    skipWaiting: async () => { state.skipped = true; },
    clients: {
      claim: async () => { state.claimed = true; },
      matchAll: async () => windows,
    },
    addEventListener: (type: string, listener: Listener) => { listeners.set(type, listener); },
  };
  sandbox['self'] = sandbox;
  vm.runInNewContext(source, sandbox);
  const wait = async (type: string) => {
    let pending: Promise<unknown> = Promise.resolve();
    listeners.get(type)?.({ waitUntil: (p: Promise<unknown>) => { pending = Promise.resolve(p); } });
    await pending;
  };
  const settleRefresh = async (ms = 800) => { await new Promise(resolve => setTimeout(resolve, ms)); };
  const message = (data: unknown) => { listeners.get('message')?.({ data }); };
  const navigate = async (path: string) => {
    let responded: Promise<Response> | undefined;
    listeners.get('fetch')?.({
      request: { method: 'GET', mode: 'navigate', url: `${ORIGIN}${path}` },
      respondWith: (p: Promise<Response>) => { responded = Promise.resolve(p); },
    });
    assert.ok(responded);
    return responded;
  };
  const get = async (path: string) => {
    let responded: Promise<Response> | undefined;
    listeners.get('fetch')?.({
      request: { method: 'GET', mode: 'cors', url: `${ORIGIN}${path}` },
      respondWith: (p: Promise<Response>) => { responded = Promise.resolve(p); },
    });
    assert.ok(responded);
    return responded;
  };
  return { caches, state, wait, settleRefresh, navigate, get, message };
};

const swSource = () => readFileSync(here('../dist/sw.js'), 'utf8');
const cacheName = (sw: string) => {
  const name = /const CACHE = '([^']+)'/.exec(sw)?.[1];
  assert.ok(name);
  return name;
};
const basic = (body: string, type = 'text/plain') => {
  const res = new Response(body, { status: 200, headers: { 'content-type': type } });
  Object.defineProperty(res, 'type', { value: 'basic' });
  const clone = res.clone.bind(res);
  res.clone = () => basicClone(clone(), type);
  return res;
};
const basicClone = (res: Response, type: string) => {
  Object.defineProperty(res, 'type', { value: 'basic' });
  const clone = res.clone.bind(res);
  res.clone = () => basicClone(clone(), type);
  return res;
};
const pathOf = (input: RequestInfo | URL) => {
  if (typeof input === 'string') return input.startsWith('http') ? new URL(input).pathname : input;
  if (input instanceof URL) return input.pathname;
  return new URL(input.url).pathname;
};
const settleStore = () => new Promise(resolve => setTimeout(resolve, 20));

test('install waits, a skip message takes over, activate claims, and every cache except the current one is removed', async () => {
  const sw = swSource();
  const current = cacheName(sw);
  const fetchImpl: typeof fetch = async (input) => basic(`fresh:${pathOf(input)}`);
  const worker = loadWorker(sw, fetchImpl);
  await worker.caches.open('kanithanj-v2-old');
  await worker.caches.open('other-cache');
  await worker.wait('install');
  assert.equal(worker.state.skipped, false);
  worker.message({ type: 'sw-skip' });
  assert.equal(worker.state.skipped, true);
  await worker.wait('activate');
  await worker.settleRefresh(20);
  assert.equal(worker.state.claimed, true);
  const keys = await worker.caches.keys();
  assert.equal(keys.includes(current), true);
  assert.equal(keys.includes('kanithanj-v2-old'), false);
  assert.equal(keys.includes('other-cache'), false);
});

test('navigations hit the network first and use the cache only when fetch rejects', async () => {
  const sw = swSource();
  const current = cacheName(sw);
  const calls: string[] = [];
  let online = true;
  const fetchImpl: typeof fetch = async (input) => {
    const path = pathOf(input);
    calls.push(path);
    if (!online) throw new TypeError('offline');
    return basic(`fresh:${path}`, 'text/html');
  };
  const worker = loadWorker(sw, fetchImpl);
  await worker.wait('install');
  await worker.wait('activate');
  await worker.settleRefresh(20);
  const cache = await worker.caches.open(current);
  await cache.put('/', basic('stale:/', 'text/html'));
  calls.length = 0;
  online = false;
  const offlineHit = await worker.navigate('/');
  assert.equal(await offlineHit.text(), 'stale:/');
  assert.equal(calls.includes('/'), true);
  online = true;
  calls.length = 0;
  const live = await worker.navigate('/');
  assert.equal(await live.text(), 'fresh:/');
  assert.equal(calls.includes('/'), true);
  await settleStore();
  online = false;
  const cached = await worker.navigate('/');
  assert.equal(await cached.text(), 'fresh:/');
  online = true;
  calls.length = 0;
  const clean = await worker.navigate('/privacy.html');
  assert.equal(await clean.text(), 'fresh:/privacy');
  assert.equal(calls.includes('/privacy'), true);
});

test('hashed static assets stay cache-first', async () => {
  const sw = swSource();
  const hashed = /\/assets\/index-[\w-]+\.js/.exec(sw)?.[0] ?? [...sw.matchAll(/"(\/assets\/[^"]+\.js)"/g)].map(m => m[1]!).find(p => /\/assets\/index-/.test(p));
  assert.ok(hashed);
  const calls: string[] = [];
  const fetchImpl: typeof fetch = async (input) => {
    const path = pathOf(input);
    calls.push(path);
    return basic(`fresh:${path}`);
  };
  const worker = loadWorker(sw, fetchImpl);
  await worker.wait('install');
  await worker.wait('activate');
  await worker.settleRefresh(20);
  calls.length = 0;
  const hit = await worker.get(hashed);
  assert.equal(await hit.text(), `fresh:${hashed}`);
  assert.deepEqual(calls, []);
});

test('activate claims and returns without waiting for the handshake or navigation', async () => {
  const sw = swSource();
  const stale = fakeClient({ reply: null });
  const worker = loadWorker(sw, async (input) => basic(`fresh:${pathOf(input)}`), [stale]);
  await worker.wait('install');
  const started = Date.now();
  await worker.wait('activate');
  assert.equal(worker.state.claimed, true);
  assert.ok(Date.now() - started < 200);
  assert.deepEqual(stale.navigated, []);
});

test('after activate a window that does not answer the handshake is left alone', async () => {
  const sw = swSource();
  const stale = fakeClient({ reply: null });
  const worker = loadWorker(sw, async (input) => basic(`fresh:${pathOf(input)}`), [stale]);
  await worker.wait('install');
  await worker.wait('activate');
  await worker.settleRefresh();
  assert.deepEqual(stale.navigated, []);
  assert.deepEqual(stale.notices, []);
});

test('after activate a window that answers unsaved false on another build is navigated once', async () => {
  const sw = swSource();
  const clean = fakeClient({ reply: { build: 'kanithanj-v2-old', unsaved: false } });
  const worker = loadWorker(sw, async (input) => basic(`fresh:${pathOf(input)}`), [clean]);
  await worker.wait('install');
  await worker.wait('activate');
  await worker.settleRefresh();
  assert.deepEqual(clean.navigated, [clean.url]);
  assert.deepEqual(clean.notices, []);
});

test('activate never navigates a window that is already on the current build', async () => {
  const sw = swSource();
  const current = fakeClient({ reply: { build: cacheName(sw), unsaved: false } });
  const worker = loadWorker(sw, async (input) => basic(`fresh:${pathOf(input)}`), [current]);
  await worker.wait('install');
  await worker.wait('activate');
  await worker.settleRefresh();
  assert.deepEqual(current.navigated, []);
  assert.deepEqual(current.notices, []);
});

test('activate skips a window with unsaved input and asks it to show the Refresh notice', async () => {
  const sw = swSource();
  const dirty = fakeClient({ reply: { build: 'kanithanj-v2-old', unsaved: true } });
  const worker = loadWorker(sw, async (input) => basic(`fresh:${pathOf(input)}`), [dirty]);
  await worker.wait('install');
  await worker.wait('activate');
  await worker.settleRefresh();
  assert.deepEqual(dirty.navigated, []);
  assert.equal(dirty.notices.length, 1);
});

test('a late unsaved handshake after the timeout cancels navigation and shows the Refresh notice', async () => {
  const sw = swSource();
  assert.match(sw, /const HELLO_MS = 500;/);
  const late = fakeClient({ reply: { build: 'kanithanj-v2-old', unsaved: true }, delayMs: 560 });
  const worker = loadWorker(sw, async (input) => basic(`fresh:${pathOf(input)}`), [late]);
  await worker.wait('install');
  await worker.wait('activate');
  await worker.settleRefresh(900);
  assert.deepEqual(late.navigated, []);
  assert.equal(late.notices.length, 1);
});

test('registration watches worker updates and does not reload on every controllerchange', () => {
  const main = readFileSync(here('../src/main.tsx'), 'utf8');
  const update = readFileSync(here('../src/sw-update.ts'), 'utf8');
  assert.match(main, /watchUpdates/);
  assert.doesNotMatch(main, /controllerchange[\s\S]*location\.reload\(\)/);
  assert.match(update, /New version available/);
  assert.match(update, /pointerdown/);
  assert.match(update, /keydown/);
  assert.match(update, /input/);
});
