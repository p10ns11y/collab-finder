import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { next, START } from '../src/flow.ts';

const here = (p: string) => new URL(p, import.meta.url);
const app = readFileSync(here('../src/App.tsx'), 'utf8');
const flow = readFileSync(here('../src/flow.ts'), 'utf8');
const tools = readFileSync(here('../src/webmcp.ts'), 'utf8');
const spec = readFileSync(here('../../../spec/tla/WebTraps.tla'), 'utf8');

test('the View kinds in flow.ts equal the Ready set in WebTraps.tla', () => {
  const block = /type View =([\s\S]*?);\n/.exec(flow)?.[1] ?? '';
  const viewKinds = [...block.matchAll(/kind: '([a-zA-Z]+)'/g)].map(m => m[1]!).sort();
  const ready = (/Ready == \{([^}]*)\}/.exec(spec)?.[1] ?? '').split(',').map(x => x.trim().replace(/"/g, '')).filter(Boolean).sort();
  assert.ok(viewKinds.length > 0);
  assert.deepEqual(viewKinds, ready);
});

test('every form field resets the view, as Edit does in the spec', () => {
  for (const setter of ['setDescription', 'setGoal', 'setLikes', 'setRegions', 'setRemote', 'setProductOnly']) {
    const handler = new RegExp(`onChange=\\{(?:e|\\(\\)) => \\{ ${setter}\\([^;]*\\); formChanged\\(\\); \\}\\}`);
    assert.match(app, handler, setter);
  }
  assert.match(app, /const formChanged = \(\) => \{ setKeptZero\(false\); send\(\{ type: 'EDIT' \}\); \};/);
  const edited = next({ ...START, step: 'find', view: { kind: 'inputError', msg: 'x' } }, { type: 'EDIT' });
  assert.equal(edited?.view.kind, 'idle');
  assert.match(tools, /if \(base !== v\) return summarizeRoles\(\{ stateVersion: v, result: null, verdict: 'refused', error: `StaleWrite/);
  assert.match(spec, /WidenFilters ==[\s\S]*?state' = "matching"/);
});

test('the likes box is form state in the spec: shown results match it and personal details in it stop the match', () => {
  assert.match(app, /const ask = \{ description: over\?\.description \?\? description, goal: over\?\.goal \?\? goal, likes,[^\n]*\n\s*const r = match\(ask, pool\);/);
  assert.match(app, /findPii\(`\$\{description\}\\n\$\{goal\}\\n\$\{likes\}`\)/);
  assert.match(spec, /ShownMatchesForm == state \\in Shown => shownFor = input \/\\ shownLikes = likes/);
  assert.match(spec, /Edit ==[\s\S]*?likes' = l/);
  assert.match(spec, /\[\] i = "pii" \\\/ l = "pii" -> "piiWarning"/);
});

test('form text stays in the tab: no storage API and the pool load is the only fetch', () => {
  assert.doesNotMatch(app, /localStorage|sessionStorage|indexedDB|document\.cookie|sendBeacon|XMLHttpRequest|WebSocket/);
  assert.equal([...app.matchAll(/\bfetch\(/g)].length, 1);
  assert.match(app, /fetch\(`\$\{path\}\$\{bust\}`, \{ credentials: 'same-origin'/);
});

const headers = JSON.parse(readFileSync(here('../vercel.json'), 'utf8')) as { headers: Array<{ source: string; headers: Array<{ key: string; value: string }> }> };
const global = headers.headers.find(h => h.source === '/(.*)')?.headers ?? [];
const header = (k: string) => global.find(h => h.key.toLowerCase() === k.toLowerCase())?.value;

test('vercel.json carries the CSP and security headers on every path', () => {
  const csp = header('Content-Security-Policy') ?? '';
  const directives = new Map(csp.split(';').map(d => d.trim()).filter(Boolean).map(d => { const [k, ...v] = d.split(/\s+/); return [k!, v.join(' ')] as const; }));
  const want: Record<string, string> = {
    'default-src': "'self'", 'script-src': "'self'", 'style-src': "'self'", 'connect-src': "'self'", 'img-src': "'self' data:",
    'worker-src': "'self'", 'frame-ancestors': "'none'", 'base-uri': "'none'", 'form-action': "'none'", 'object-src': "'none'",
  };
  for (const [k, v] of Object.entries(want)) assert.equal(directives.get(k), v, k);
  assert.ok(!/unsafe-inline|unsafe-eval|\*|https?:/.test(csp), 'no wildcard, unsafe or remote source');
  assert.equal(header('Referrer-Policy'), 'no-referrer');
  assert.equal(header('X-Content-Type-Options'), 'nosniff');
  assert.equal(header('X-Robots-Tag'), undefined);
  assert.match(header('Permissions-Policy') ?? '', /camera=\(\).*microphone=\(\).*geolocation=\(\)/);
  const sw = headers.headers.find(h => h.source === '/sw.js')?.headers ?? [];
  assert.equal(sw.find(h => h.key.toLowerCase() === 'cache-control')?.value, 'no-cache');
});

test('the built page needs nothing the CSP blocks', { skip: !existsSync(here('../dist/index.html')) }, () => {
  const html = readFileSync(here('../dist/index.html'), 'utf8');
  assert.ok(!/<script(?![^>]*\bsrc=)[^>]*>/i.test(html), 'no inline script');
  assert.ok(!/<style[\s>]/i.test(html), 'no inline style element');
  assert.ok(!/\son[a-z]+=/i.test(html), 'no inline handlers');
  for (const m of html.matchAll(/(?:src|href)="([^"]+)"/g)) assert.ok(/^(\/|data:)/.test(m[1]!), m[1]);
});

test('the find-roles form is annotated for WebMCP and never auto-submits an apply or send', () => {
  assert.match(app, /toolname="find_roles_form"/);
  assert.match(app, /tooldescription=/);
  assert.doesNotMatch(app, /toolautosubmit/);
  const webmcp = readFileSync(here('../src/webmcp.ts'), 'utf8');
  const tools = readFileSync(here('../src/page-tools.ts'), 'utf8');
  assert.doesNotMatch(webmcp, /toolautosubmit/);
  assert.doesNotMatch(tools, /toolautosubmit/);
  const catalog = readFileSync(here('../src/tool-catalog.ts'), 'utf8');
  for (const name of ['find_roles', 'tailor_cv', 'show_apply_pack']) {
    assert.match(webmcp, new RegExp(`pageTool\\('` + name + `'\\)`));
    assert.match(catalog, new RegExp(`name: '` + name + `'`));
  }
});
