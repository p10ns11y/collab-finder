import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  ENTRY_BYTE_CAP,
  OFFICIAL_PROJECT_ID,
  assertRealPoolReport,
  assertSafePoolUrl,
  checkEntrySize,
  checkOutputContents,
  downloadPublishedPool,
  poolSha256,
  runDeployBuild,
  selectPoolSource,
  type CombinedPool,
  type FetchLike,
} from '../scripts/deploy-build.ts';
import { BUNDLED_CATALOG } from '../tests/fixtures/direction-catalog.fixture.ts';

const webRoot = fileURLToPath(new URL('..', import.meta.url));
const repoRoot = fileURLToPath(new URL('../../..', import.meta.url));
const leakScript = join(repoRoot, 'scripts/ci-client-leak.mjs');

const sampleRow = {
  id: 'greenhouse:1',
  source: 'greenhouse',
  company: 'Northwind Labs',
  title: 'Platform engineer',
  url: 'https://jobs.example.com/northwind/1',
  location: 'Remote',
  remote: 'remote' as const,
  region: 'US',
  role_tags: ['backend'],
  seniority: 'senior',
  posted_at: '2026-11-04',
  status: 'open' as const,
  status_checked_at: '2026-11-19T19:42:26Z',
};

const combined = (rows: unknown[] = [sampleRow], version = 'v0-2026-11-22'): CombinedPool => ({
  version,
  checkedRange: { from: '2026-11-22T22:43:16Z', to: '2026-11-22T22:43:17Z' },
  rows,
});

const jsonResponse = (body: unknown, status = 200): Response =>
  new Response(typeof body === 'string' ? body : JSON.stringify(body), { status });

const mockFetch = (routes: Record<string, unknown | string | (() => Response | Promise<Response>)>): FetchLike =>
  async (input) => {
    const hit = routes[input];
    if (hit === undefined) return jsonResponse({ error: 'missing' }, 404);
    if (typeof hit === 'function') return hit();
    return jsonResponse(hit);
  };

test('official production and official preview select the real pool', () => {
  assert.deepEqual(selectPoolSource({ VERCEL: '1', VERCEL_ENV: 'production', VERCEL_PROJECT_ID: OFFICIAL_PROJECT_ID }, []), { ok: true, mode: 'real' });
  assert.deepEqual(selectPoolSource({ VERCEL: '1', VERCEL_ENV: 'preview', VERCEL_PROJECT_ID: OFFICIAL_PROJECT_ID }, []), { ok: true, mode: 'real' });
  assert.deepEqual(selectPoolSource({ VERCEL: '1', VERCEL_GIT_REPO_OWNER: 'p10ns11y', VERCEL_GIT_REPO_SLUG: 'collab-finder' }, []), { ok: true, mode: 'real' });
});

test('forks and local builds select synthetic data, and unidentified Vercel builds fail', () => {
  assert.deepEqual(selectPoolSource({}, []), { ok: true, mode: 'synthetic' });
  assert.deepEqual(selectPoolSource({ VERCEL: '1', VERCEL_PROJECT_ID: 'prj_other' }, []), { ok: true, mode: 'synthetic' });
  assert.deepEqual(selectPoolSource({ VERCEL: '1', VERCEL_GIT_REPO_OWNER: 'someone', VERCEL_GIT_REPO_SLUG: 'collab-finder' }, []), { ok: true, mode: 'synthetic' });
  const missing = selectPoolSource({ VERCEL: '1' }, []);
  assert.equal(missing.ok, false);
  if (!missing.ok) assert.match(missing.reason, /system environment variables are missing/);
});

test('sharded and single-file downloads reconstruct the same pool', async () => {
  const pool = combined();
  const dirA = mkdtempSync(join(tmpdir(), 'pool-a-'));
  const dirB = mkdtempSync(join(tmpdir(), 'pool-b-'));
  const single = await downloadPublishedPool('https://kanithanj-ai.vercel.app/pool.json', dirA, mockFetch({
    'https://kanithanj-ai.vercel.app/pool.json': pool,
  }));
  const sharded = await downloadPublishedPool('https://kanithanj-ai.vercel.app/pool.json', dirB, mockFetch({
    'https://kanithanj-ai.vercel.app/pool.json': { version: pool.version, checkedRange: pool.checkedRange, shards: ['pool-0.json'] },
    'https://kanithanj-ai.vercel.app/pool-0.json': { rows: pool.rows },
  }));
  assert.deepEqual(single.pool, sharded.pool);
  assert.equal(poolSha256(single.pool), poolSha256(sharded.pool));
});

test('download failure, invalid JSON, unsafe shard name, unexpected host, hash mismatch, and empty pool fail without falling back', async () => {
  await assert.rejects(() => downloadPublishedPool('https://kanithanj-ai.vercel.app/pool.json', mkdtempSync(join(tmpdir(), 'pool-fail-')), async () => {
    throw new Error('network');
  }));
  await assert.rejects(() => downloadPublishedPool('https://kanithanj-ai.vercel.app/pool.json', mkdtempSync(join(tmpdir(), 'pool-json-')), mockFetch({
    'https://kanithanj-ai.vercel.app/pool.json': '{',
  })));
  await assert.rejects(() => downloadPublishedPool('https://kanithanj-ai.vercel.app/pool.json', mkdtempSync(join(tmpdir(), 'pool-shard-')), mockFetch({
    'https://kanithanj-ai.vercel.app/pool.json': { version: 'v0-2026-11-22', checkedRange: { from: 'a', to: 'b' }, shards: ['../secret.json'] },
  })));
  assert.throws(() => assertSafePoolUrl('https://evil.example/pool.json'));
  await assert.rejects(() => downloadPublishedPool('https://kanithanj-ai.vercel.app/pool.json', mkdtempSync(join(tmpdir(), 'pool-empty-')), mockFetch({
    'https://kanithanj-ai.vercel.app/pool.json': combined([]),
  })));
  const fakeRoot = mkdtempSync(join(tmpdir(), 'deploy-root-'));
  const dist = join(fakeRoot, 'dist');
  mkdirSync(dist, { recursive: true });
  writeFileSync(join(dist, 'marker.txt'), 'keep');
  writeFileSync(join(fakeRoot, 'pool-source.json'), readFileSync(join(webRoot, 'pool-source.json')));
  const code = await runDeployBuild({
    env: { VERCEL: '1', VERCEL_ENV: 'production', VERCEL_PROJECT_ID: OFFICIAL_PROJECT_ID },
    argv: [],
    webRoot: fakeRoot,
    repoRoot,
    fetchImpl: mockFetch({
      'https://kanithanj-ai.vercel.app/pool.json': combined([sampleRow], 'v0-other'),
    }),
  });
  assert.equal(code, 1);
  assert.equal(existsSync(dist), false);
});

test('a pool with a personal field fails the privacy scan', () => {
  const dir = mkdtempSync(join(tmpdir(), 'pool-pii-'));
  const path = join(dir, 'pool.json');
  writeFileSync(path, JSON.stringify(combined([{ ...sampleRow, fit_score: 12 }])));
  const result = spawnSync(process.execPath, ['scripts/prepare-pool.ts'], {
    cwd: webRoot,
    env: { ...process.env, SCAN_ONLY: '1', POOL_PATH: path },
    encoding: 'utf8',
  });
  assert.notEqual(result.status, 0);
});

test('fixture content, including an escaped fixture string, fails the deployment leak check', () => {
  const title = BUNDLED_CATALOG[0]?.move.title ?? '';
  assert.ok(title.length > 0);
  const escaped = [...title].map(ch => `\\u${ch.charCodeAt(0).toString(16).padStart(4, '0')}`).join('');
  const dir = mkdtempSync(join(tmpdir(), 'leak-fix-'));
  mkdirSync(join(dir, 'assets'), { recursive: true });
  writeFileSync(join(dir, 'index.html'), '<script type="module" src="/assets/index.js"></script>');
  writeFileSync(join(dir, 'assets/index.js'), `const leaked="${escaped}";`);
  writeFileSync(join(dir, 'pool.json'), JSON.stringify({ version: 'v0-2026-11-22', rows: [] }));
  const result = spawnSync(process.execPath, [leakScript, dir, '--deployment'], { encoding: 'utf8' });
  assert.equal(result.status, 1);
  assert.match(result.stderr, /fixture marker|sample catalog entry/);
  assert.equal(result.stderr.includes(title), false);
});

test('synthetic data fails in real-pool mode and passes in synthetic mode', () => {
  const source = JSON.parse(readFileSync(join(webRoot, 'pool-source.json'), 'utf8')) as { version: string; rows: number; sha256: string; url: string };
  assert.throws(() => assertRealPoolReport({
    kind: 'synthetic',
    version: 'v0-sample-synthetic',
    rows: 300,
    checkedRange: { from: 'a', to: 'b' },
    sha256: '00',
    findings: { personalKeys: 0, unknownKeys: 0, emails: 0, phones: 0, idNumbers: 0 },
  }, source));
  const dir = mkdtempSync(join(tmpdir(), 'leak-syn-'));
  writeFileSync(join(dir, 'index.html'), 'ok');
  writeFileSync(join(dir, 'pool.json'), JSON.stringify({ version: 'v0-sample-synthetic', checkedRange: { from: 'a', to: 'b' }, rows: [] }));
  const real = spawnSync(process.execPath, [leakScript, dir, '--deployment'], { encoding: 'utf8' });
  const synthetic = spawnSync(process.execPath, [leakScript, dir, '--deployment-synthetic'], { encoding: 'utf8' });
  assert.equal(real.status, 1);
  assert.equal(synthetic.status, 0);
});

test('entry size of 396015 passes; 396016, a missing entry, and a missing output file fail', () => {
  const passDir = mkdtempSync(join(tmpdir(), 'entry-pass-'));
  mkdirSync(join(passDir, 'assets'));
  writeFileSync(join(passDir, 'index.html'), '<script type="module" src="/assets/index.js"></script>');
  writeFileSync(join(passDir, 'assets/index.js'), 'x'.repeat(ENTRY_BYTE_CAP));
  assert.equal(checkEntrySize(passDir).bytes, ENTRY_BYTE_CAP);
  const overDir = mkdtempSync(join(tmpdir(), 'entry-over-'));
  mkdirSync(join(overDir, 'assets'));
  writeFileSync(join(overDir, 'index.html'), '<script type="module" src="/assets/index.js"></script>');
  writeFileSync(join(overDir, 'assets/index.js'), 'x'.repeat(ENTRY_BYTE_CAP + 1));
  assert.throws(() => checkEntrySize(overDir));
  const missingEntry = mkdtempSync(join(tmpdir(), 'entry-none-'));
  writeFileSync(join(missingEntry, 'index.html'), '<html></html>');
  assert.throws(() => checkEntrySize(missingEntry));
  const missingFile = mkdtempSync(join(tmpdir(), 'entry-miss-'));
  writeFileSync(join(missingFile, 'index.html'), '<script type="module" src="/assets/index.js"></script>');
  assert.throws(() => checkEntrySize(missingFile));
});

test('an unexpected output file fails', () => {
  const dir = mkdtempSync(join(tmpdir(), 'out-extra-'));
  mkdirSync(join(dir, 'assets'));
  writeFileSync(join(dir, 'index.html'), '<script type="module" src="/assets/index.js"></script>');
  writeFileSync(join(dir, 'sw.js'), 'sw');
  writeFileSync(join(dir, 'pool.json'), JSON.stringify({ version: 'v0', checkedRange: { from: 'a', to: 'b' }, rows: [] }));
  writeFileSync(join(dir, 'assets/index.js'), 'x');
  writeFileSync(join(dir, 'assets/font.woff2'), 'w');
  checkOutputContents(dir);
  writeFileSync(join(dir, 'notes.txt'), 'nope');
  assert.throws(() => checkOutputContents(dir));
});

test('a failing child process makes the deployment build fail and removes dist', async () => {
  const fakeRoot = mkdtempSync(join(tmpdir(), 'deploy-child-'));
  const dist = join(fakeRoot, 'dist');
  mkdirSync(dist, { recursive: true });
  writeFileSync(join(dist, 'stale.txt'), 'stale');
  const code = await runDeployBuild({
    env: {},
    argv: [],
    webRoot: fakeRoot,
    repoRoot,
    spawn: (() => ({ status: 1, signal: null, error: undefined, stdout: '', stderr: '', pid: 0, output: ['', '', ''] })) as typeof spawnSync,
  });
  assert.equal(code, 1);
  assert.equal(existsSync(dist), false);
});

test('apps/web/vercel.json has the required build settings', () => {
  const conf = JSON.parse(readFileSync(join(webRoot, 'vercel.json'), 'utf8')) as Record<string, unknown>;
  assert.equal(conf['framework'], null);
  assert.equal(conf['installCommand'], 'cd ../.. && corepack pnpm@10.33.4 install --frozen-lockfile');
  assert.equal(conf['buildCommand'], 'node scripts/deploy-build.ts');
  assert.equal(conf['outputDirectory'], 'dist');
  assert.equal(conf['cleanUrls'], true);
});
