import { test } from 'node:test';
import assert from 'node:assert/strict';
import { watchUpdates, type UpdateHost } from '../src/sw-update.ts';

type Handler = (event?: { type?: string; data?: unknown; ports?: MessagePort[] }) => void;

const fakeHost = (opts: { controller: object | null; waiting?: object | null }) => {
  const listeners = new Map<string, Handler[]>();
  const winListeners = new Map<string, Handler[]>();
  const nodes: Array<Record<string, unknown>> = [];
  let reloads = 0;
  const skips: unknown[] = [];
  const add = (map: Map<string, Handler[]>, type: string, fn: Handler) => {
    map.set(type, [...(map.get(type) ?? []), fn]);
  };
  const fire = (map: Map<string, Handler[]>, type: string, extra: { data?: unknown; ports?: MessagePort[] } = {}) => {
    for (const fn of map.get(type) ?? []) fn({ type, ...extra });
  };
  const makeEl = (tag: string) => {
    const el: Record<string, unknown> = {
      tag, id: '', className: '', textContent: '', type: '', children: [] as unknown[],
      attrs: {} as Record<string, string>,
      setAttribute(k: string, v: string) { (this['attrs'] as Record<string, string>)[k] = v; },
      append(...kids: unknown[]) { (this['children'] as unknown[]).push(...kids); },
      addEventListener(type: string, fn: Handler) { this[`on${type}`] = fn; },
    };
    return el;
  };
  const waiting = opts.waiting ? { ...opts.waiting, postMessage: (data: unknown) => { skips.push(data); } } : null;
  const registration = {
    waiting,
    installing: null as { state: string; addEventListener: (type: string, fn: Handler) => void; postMessage?: (data: unknown) => void } | null,
    addEventListener: (type: string, fn: Handler) => add(listeners, `reg:${type}`, fn),
  };
  const host = {
    sw: {
      controller: opts.controller,
      register: async () => registration,
      getRegistration: async () => registration,
      addEventListener: (type: string, fn: Handler) => add(listeners, type, fn),
    },
    doc: {
      body: { append: (node: unknown) => { nodes.push(node as Record<string, unknown>); } },
      getElementById: (id: string) => nodes.find(n => n['id'] === id) ?? null,
      createElement: (tag: string) => makeEl(tag),
      querySelector: () => ({ getAttribute: () => 'kanithanj-v2-now' }),
      querySelectorAll: () => [],
    },
    win: {
      addEventListener: (type: string, fn: Handler) => add(winListeners, type, fn),
      location: { reload: () => { reloads += 1; } },
    },
    store: {
      data: new Map<string, string>(),
      getItem(k: string) { return this.data.get(k) ?? null; },
      setItem(k: string, v: string) { this.data.set(k, v); },
      removeItem(k: string) { this.data.delete(k); },
    },
  };
  return {
    host: host as unknown as UpdateHost, nodes, registration,
    reloads: () => reloads,
    skips: () => skips,
    fireSw: (type: string, extra?: { data?: unknown; ports?: MessagePort[] }) => fire(listeners, type, extra),
    fireWin: (type: string) => fire(winListeners, type),
    notice: () => nodes.find(n => n['id'] === 'sw-refresh'),
  };
};

test('the refresher appears when a worker is waiting', async () => {
  const env = fakeHost({ controller: {}, waiting: null });
  await watchUpdates(env.host);
  env.fireWin('pointerdown');
  env.registration.waiting = {};
  env.fireSw('controllerchange');
  const bar = env.notice();
  assert.ok(bar);
  const kids = bar['children'] as Array<Record<string, unknown>>;
  const status = kids.find(k => (k['attrs'] as Record<string, string>)['role'] === 'status');
  const button = kids.find(k => k['tag'] === 'button');
  assert.equal(status?.['textContent'], 'New version available');
  assert.equal((status?.['attrs'] as Record<string, string>)['aria-live'], 'polite');
  assert.equal(button?.['textContent'], 'Refresh');
  assert.equal(env.reloads(), 0);
});

test('no auto-reload after interaction; the notice waits for Refresh', async () => {
  const env = fakeHost({ controller: {}, waiting: null });
  await watchUpdates(env.host);
  env.fireWin('pointerdown');
  env.registration.waiting = {};
  env.fireSw('controllerchange');
  assert.equal(env.reloads(), 0);
  assert.ok(env.notice());
  const button = (env.notice()!['children'] as Array<Record<string, unknown>>).find(k => k['tag'] === 'button');
  (button?.['onclick'] as Handler | undefined)?.();
  (button?.['onclick'] as Handler | undefined)?.();
  assert.equal(env.reloads(), 1);
});

test('a waiting worker is asked to take over and reloads once after it takes control', async () => {
  const env = fakeHost({ controller: {}, waiting: {} });
  await watchUpdates(env.host);
  assert.deepEqual(env.skips(), [{ type: 'sw-skip' }]);
  assert.equal(env.reloads(), 0);
  env.fireSw('controllerchange');
  assert.equal(env.reloads(), 1);
  assert.equal(env.notice(), undefined);
});

test('auto-reload once when a new worker takes control before any interaction', async () => {
  const env = fakeHost({ controller: {}, waiting: null });
  await watchUpdates(env.host);
  env.fireSw('controllerchange');
  env.fireSw('controllerchange');
  assert.equal(env.reloads(), 1);
  assert.equal(env.notice(), undefined);
});

test('the page answers the build handshake and reports unsaved typed fields', async () => {
  const { answerHello, hasUnsavedInput } = await import('../src/sw-update.ts');
  const field = { value: 'typed role', defaultValue: '' };
  const doc = { querySelector: () => ({ getAttribute: () => 'kanithanj-v2-now' }), querySelectorAll: () => [field] };
  assert.equal(hasUnsavedInput(doc as unknown as Document), true);
  assert.deepEqual(answerHello(doc as unknown as Document), { type: 'sw-hello', build: 'kanithanj-v2-now', unsaved: true });
});

test('a sw-refresh message shows the existing notice', async () => {
  const env = fakeHost({ controller: {}, waiting: null });
  await watchUpdates(env.host);
  env.fireWin('pointerdown');
  env.fireSw('message', { data: { type: 'sw-refresh' } });
  env.fireSw('message', { data: { type: 'sw-refresh' } });
  env.fireSw('controllerchange');
  assert.equal(env.nodes.filter(n => n['id'] === 'sw-refresh').length, 1);
  assert.equal(env.reloads(), 0);
});

test('a hello reply does not show the notice or reload', async () => {
  const env = fakeHost({ controller: {}, waiting: null });
  await watchUpdates(env.host);
  const replies: unknown[] = [];
  env.fireSw('message', { data: { type: 'sw-hello' }, ports: [{ postMessage: (data: unknown) => { replies.push(data); } } as unknown as MessagePort] });
  assert.equal(replies.length, 1);
  assert.equal(env.notice(), undefined);
  assert.equal(env.reloads(), 0);
});

test('first install neither reloads nor shows the refresher', async () => {
  const env = fakeHost({ controller: null, waiting: null });
  await watchUpdates(env.host);
  env.host.sw.controller = {};
  env.fireSw('controllerchange');
  assert.equal(env.reloads(), 0);
  assert.equal(env.notice(), undefined);
});
