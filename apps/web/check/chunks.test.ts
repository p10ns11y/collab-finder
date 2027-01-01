import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const dist = fileURLToPath(new URL('../dist/', import.meta.url));

test('main entry chunk stays within 5% of the recorded baseline', () => {
  const html = readFileSync(join(dist, 'index.html'), 'utf8');
  const src = /<script type="module"[^>]*\bsrc="(\/assets\/[^"]+\.js)"/.exec(html)?.[1];
  assert.ok(src);
  const bytes = statSync(join(dist, src)).size;
  const baseline = JSON.parse(readFileSync(new URL('./entry-chunk-baseline.json', import.meta.url), 'utf8')) as { entryBytes: number };
  assert.ok(baseline.entryBytes > 0);
  assert.ok(bytes * 100 <= baseline.entryBytes * 105, `entry ${bytes} B is more than 5% over baseline ${baseline.entryBytes} B`);
});

test('xstate runs only inside the lazy results-screen chunk', () => {
  const html = readFileSync(join(dist, 'index.html'), 'utf8');
  const src = /<script type="module"[^>]*\bsrc="(\/assets\/[^"]+\.js)"/.exec(html)?.[1];
  assert.ok(src);
  const runtime = (f: string) => readFileSync(join(dist, f), 'utf8').includes('xstate.init');
  const assets = readdirSync(join(dist, 'assets')).filter(f => f.endsWith('.js')).map(f => `/assets/${f}`);
  const results = assets.filter(f => /\/results-screen-[^/]+\.js$/.test(f));
  assert.equal(results.length, 1);
  assert.deepEqual(assets.filter(runtime).sort(), results.sort());
  assert.equal(runtime(src), false);
});
