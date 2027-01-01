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
  const slot = makeEl('div');
  const host = {
    sw: {
      controller: opts.controller,
      register: async () => registration,
      getRegistration: async () => registration,
      addEventListener: (type: string, fn: Handler) => add(listeners, type, fn),
      removeEventListener: (type: string, fn: Handler) => {
        listeners.set(type, (listeners.get(type) ?? []).filter(item => item !== fn));
      },
    },
    doc: {
      body: {
        append: (node: unknown) => { nodes.push(node as Record<string, unknown>); },
        prepend: (node: unknown) => { nodes.unshift(node as Record<string, unknown>); },
      },
      getElementById: (id: string) => (slot['children'] as Array<Record<string, unknown>>).find(n => n['id'] === id) ?? nodes.find(n => n['id'] === id) ?? null,
      createElement: (tag: string) => makeEl(tag),
      querySelector: (selector: string) => selector === '[data-sw-slot]' ? slot : ({ getAttribute: () => 'kanithanj-v2-now' }),
      querySelectorAll: () => [],
    },
    win: {
      addEventListener: (type: string, fn: Handler) => add(winListeners, type, fn),
      setTimeout: (fn: () => void) => setTimeout(fn, 0),
      location: { reload: () => { reloads += 1; } },
      MutationObserver: class {
        observe() {}
        disconnect() {}
      },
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
    notice: () => (slot['children'] as Array<Record<string, unknown>>).find(n => n['id'] === 'sw-refresh'),
  };
};

test('a waiting worker shows the notice and does not reload or take over', async () => {
  const env = fakeHost({ controller: {}, waiting: {} });
  await watchUpdates(env.host);
  assert.deepEqual(env.skips(), []);
  assert.equal(env.reloads(), 0);
  const bar = env.notice();
  assert.ok(bar);
  const kids = bar['children'] as Array<Record<string, unknown>>;
  const status = kids.find(k => (k['attrs'] as Record<string, string>)['role'] === 'status');
  const button = kids.find(k => k['tag'] === 'button');
  assert.equal(status?.['textContent'], 'A new version is ready.');
  assert.equal(button?.['textContent'], 'Reload');
});

test('Reload asks the waiting worker to take over and then reloads once', async () => {
  const env = fakeHost({ controller: {}, waiting: {} });
  await watchUpdates(env.host);
  const button = (env.notice()!['children'] as Array<Record<string, unknown>>).find(k => k['tag'] === 'button');
  (button?.['onclick'] as Handler | undefined)?.();
  await new Promise(resolve => setTimeout(resolve, 0));
  assert.deepEqual(env.skips(), [{ type: 'sw-skip' }]);
  env.fireSw('controllerchange');
  await new Promise(resolve => setTimeout(resolve, 0));
  assert.equal(env.reloads(), 1);
});

test('controllerchange alone never reloads', async () => {
  const env = fakeHost({ controller: {}, waiting: null });
  await watchUpdates(env.host);
  env.fireSw('controllerchange');
  env.fireSw('controllerchange');
  assert.equal(env.reloads(), 0);
  assert.equal(env.notice(), undefined);
});

test('first install neither reloads nor shows the notice', async () => {
  const env = fakeHost({ controller: null, waiting: null });
  await watchUpdates(env.host);
  env.host.sw.controller = {};
  env.fireSw('controllerchange');
  assert.equal(env.reloads(), 0);
  assert.equal(env.notice(), undefined);
});
