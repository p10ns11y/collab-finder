import { spawnSync, type SpawnSyncReturns } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

export const OFFICIAL_PROJECT_ID = 'prj_xsvBQJ3ApJxb10Jpg0AHqi9wg1Vo';
export const OFFICIAL_REPO_OWNER = 'p10ns11y';
export const OFFICIAL_REPO_SLUG = 'collab-finder';
export const ENTRY_BYTE_CAP = 396015;
export const DOWNLOAD_BYTE_CAP = 50 * 1024 * 1024;
export const REQUEST_TIMEOUT_MS = 30000;
export const REQUEST_ATTEMPTS = 3;

const WEB_ROOT = fileURLToPath(new URL('..', import.meta.url));
const REPO_ROOT = fileURLToPath(new URL('../../..', import.meta.url));
const DIST = join(WEB_ROOT, 'dist');
const POOL_SCAN = join(WEB_ROOT, 'pool-scan.json');
const SAMPLE_POOL = fileURLToPath(new URL('../../../packages/core/fixtures/pool.sample.json', import.meta.url));
const SOURCE_FILE = join(WEB_ROOT, 'pool-source.json');
const STATIC_FILES = ['legal.css', 'llms.txt', 'llms-full.txt', 'privacy.html', 'robots.txt'] as const;
const SHARD_NAME = /^pool-\d+\.json$/;
const ENTRY_SCRIPT = /<script\b[^>]*\btype="module"[^>]*\bsrc="(\/assets\/[^"]+\.js)"[^>]*>|<script\b[^>]*\bsrc="(\/assets\/[^"]+\.js)"[^>]*\btype="module"[^>]*>/g;

export type PoolMode = 'real' | 'synthetic';
export type FetchLike = (input: string, init?: RequestInit) => Promise<Response>;
export type SpawnLike = typeof spawnSync;
export type PoolSource = { url: string; version: string; rows: number; sha256: string };
export type CombinedPool = { version: string; checkedRange: { from: string; to: string }; rows: unknown[] };
export type ScanReport = {
  kind: string;
  version: string;
  rows: number;
  checkedRange: { from: string; to: string };
  sha256: string;
  findings: Record<string, number>;
};
export type SelectResult = { ok: true; mode: PoolMode } | { ok: false; reason: string };

export type DeployOptions = {
  env?: NodeJS.ProcessEnv;
  argv?: readonly string[];
  fetchImpl?: FetchLike;
  spawn?: SpawnLike;
  webRoot?: string;
  repoRoot?: string;
};

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);

const exactKeys = (value: Record<string, unknown>, keys: readonly string[]): boolean => {
  const got = Object.keys(value).sort();
  const want = [...keys].sort();
  return got.length === want.length && got.every((key, i) => key === want[i]);
};

export function selectPoolSource(env: NodeJS.ProcessEnv, argv: readonly string[]): SelectResult {
  if (argv.includes('--published-pool')) return { ok: true, mode: 'real' };
  if (env['VERCEL'] !== '1') return { ok: true, mode: 'synthetic' };
  const projectId = env['VERCEL_PROJECT_ID'] ?? '';
  const owner = env['VERCEL_GIT_REPO_OWNER'] ?? '';
  const slug = env['VERCEL_GIT_REPO_SLUG'] ?? '';
  if (projectId === OFFICIAL_PROJECT_ID) return { ok: true, mode: 'real' };
  if (owner === OFFICIAL_REPO_OWNER && slug === OFFICIAL_REPO_SLUG) return { ok: true, mode: 'real' };
  const hasProject = projectId.length > 0;
  const hasRepo = owner.length > 0 && slug.length > 0;
  if (!hasProject && !hasRepo) return { ok: false, reason: 'system environment variables are missing' };
  return { ok: true, mode: 'synthetic' };
}

export function assertSafePoolUrl(raw: string, base?: string): URL {
  let url: URL;
  try {
    url = base === undefined ? new URL(raw) : new URL(raw, base);
  } catch {
    throw new Error('unsafe pool url');
  }
  if (url.protocol !== 'https:') throw new Error('unsafe pool url');
  if (url.username !== '' || url.password !== '') throw new Error('unsafe pool url');
  if (url.port !== '') throw new Error('unsafe pool url');
  const host = url.hostname.toLowerCase();
  const allowed = host === 'kanithanj-ai.vercel.app' || host.endsWith('.public.blob.vercel-storage.com');
  if (!allowed) throw new Error('unsafe pool url');
  return url;
}

export function readPoolSource(path = SOURCE_FILE): PoolSource {
  const parsed: unknown = JSON.parse(readFileSync(path, 'utf8'));
  if (!isRecord(parsed)) throw new Error('invalid pool source');
  if (typeof parsed['url'] !== 'string' || typeof parsed['version'] !== 'string') throw new Error('invalid pool source');
  if (typeof parsed['rows'] !== 'number' || typeof parsed['sha256'] !== 'string') throw new Error('invalid pool source');
  return { url: parsed['url'], version: parsed['version'], rows: parsed['rows'], sha256: parsed['sha256'] };
}

const sleep = (ms: number): Promise<void> => new Promise(resolveSleep => { setTimeout(resolveSleep, ms); });

const retryableStatus = (status: number): boolean => status === 429 || status >= 500;

async function readLimited(response: Response, budget: { used: number }): Promise<Uint8Array> {
  const body = response.body;
  if (body === null) {
    const buf = new Uint8Array(await response.arrayBuffer());
    budget.used += buf.byteLength;
    if (budget.used > DOWNLOAD_BYTE_CAP) throw new Error('download exceeds size limit');
    return buf;
  }
  const reader = body.getReader();
  const chunks: Uint8Array[] = [];
  let size = 0;
  for (;;) {
    const next = await reader.read();
    if (next.done) break;
    const chunk = next.value;
    size += chunk.byteLength;
    budget.used += chunk.byteLength;
    if (budget.used > DOWNLOAD_BYTE_CAP) {
      await reader.cancel();
      throw new Error('download exceeds size limit');
    }
    chunks.push(chunk);
  }
  const out = new Uint8Array(size);
  let offset = 0;
  for (const chunk of chunks) {
    out.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return out;
}

export async function fetchPoolBytes(url: URL, fetchImpl: FetchLike, budget: { used: number }): Promise<Uint8Array> {
  let lastError: unknown;
  for (let attempt = 1; attempt <= REQUEST_ATTEMPTS; attempt++) {
    try {
      const response = await fetchImpl(url.href, {
        method: 'GET',
        redirect: 'error',
        credentials: 'omit',
        signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
      });
      if (response.status === 200) return await readLimited(response, budget);
      if (!retryableStatus(response.status) || attempt === REQUEST_ATTEMPTS) {
        throw new Error(`download failed with status ${response.status}`);
      }
    } catch (error) {
      lastError = error;
      const message = error instanceof Error ? error.message : '';
      if (message.startsWith('download failed with status') || message === 'download exceeds size limit') throw error;
      if (attempt === REQUEST_ATTEMPTS) throw new Error('download failed');
    }
    await sleep(50 * attempt);
  }
  throw lastError instanceof Error ? lastError : new Error('download failed');
}

const parseJson = (bytes: Uint8Array): unknown => {
  try {
    return JSON.parse(new TextDecoder().decode(bytes)) as unknown;
  } catch {
    throw new Error('invalid JSON');
  }
};

const checkedRangeOf = (value: unknown): { from: string; to: string } => {
  if (!isRecord(value) || !exactKeys(value, ['from', 'to'])) throw new Error('invalid pool');
  if (typeof value['from'] !== 'string' || typeof value['to'] !== 'string') throw new Error('invalid pool');
  return { from: value['from'], to: value['to'] };
};

export function canonicalPool(pool: CombinedPool): CombinedPool {
  return { version: pool.version, checkedRange: { from: pool.checkedRange.from, to: pool.checkedRange.to }, rows: pool.rows };
}

export function poolSha256(pool: CombinedPool): string {
  return createHash('sha256').update(JSON.stringify(canonicalPool(pool))).digest('hex');
}

export async function downloadPublishedPool(
  sourceUrl: string,
  destDir: string,
  fetchImpl: FetchLike = fetch,
): Promise<{ path: string; pool: CombinedPool }> {
  const source = assertSafePoolUrl(sourceUrl);
  const budget = { used: 0 };
  const top = parseJson(await fetchPoolBytes(source, fetchImpl, budget));
  if (!isRecord(top)) throw new Error('invalid pool');
  let pool: CombinedPool;
  if (exactKeys(top, ['version', 'checkedRange', 'rows'])) {
    if (typeof top['version'] !== 'string' || !Array.isArray(top['rows'])) throw new Error('invalid pool');
    pool = canonicalPool({ version: top['version'], checkedRange: checkedRangeOf(top['checkedRange']), rows: top['rows'] });
  } else if (exactKeys(top, ['version', 'checkedRange', 'shards'])) {
    if (typeof top['version'] !== 'string' || !Array.isArray(top['shards'])) throw new Error('invalid pool');
    const shards = top['shards'];
    if (shards.length === 0) throw new Error('invalid pool');
    const names: string[] = [];
    for (const shard of shards) {
      if (typeof shard !== 'string' || !SHARD_NAME.test(shard)) throw new Error('unsafe shard name');
      names.push(shard);
    }
    if (new Set(names).size !== names.length) throw new Error('unsafe shard name');
    const rows: unknown[] = [];
    const range = checkedRangeOf(top['checkedRange']);
    for (const name of names) {
      const shardUrl = assertSafePoolUrl(name, source.href);
      if (shardUrl.origin !== source.origin) throw new Error('unsafe shard name');
      const shardJson = parseJson(await fetchPoolBytes(shardUrl, fetchImpl, budget));
      if (!isRecord(shardJson) || !exactKeys(shardJson, ['rows']) || !Array.isArray(shardJson['rows'])) {
        throw new Error('invalid pool');
      }
      rows.push(...shardJson['rows']);
    }
    pool = canonicalPool({ version: top['version'], checkedRange: range, rows });
  } else {
    throw new Error('invalid pool');
  }
  if (pool.rows.length === 0) throw new Error('empty pool');
  mkdirSync(destDir, { recursive: true });
  const path = join(destDir, 'pool.json');
  writeFileSync(path, JSON.stringify(canonicalPool(pool)));
  return { path, pool };
}

const childEnv = (base: NodeJS.ProcessEnv, poolPath: string, scanOnly: boolean): NodeJS.ProcessEnv => {
  const env: NodeJS.ProcessEnv = { ...base, POOL_PATH: poolPath };
  if (scanOnly) env['SCAN_ONLY'] = '1';
  else delete env['SCAN_ONLY'];
  return env;
};

const spawnOk = (result: SpawnSyncReturns<string>): boolean =>
  result.error === undefined && result.signal === null && result.status === 0;

const parseReport = (text: string): ScanReport => {
  const line = text.trim().split('\n').filter(Boolean).at(-1) ?? '';
  const parsed: unknown = JSON.parse(line);
  if (!isRecord(parsed)) throw new Error('invalid scan report');
  if (typeof parsed['kind'] !== 'string' || typeof parsed['version'] !== 'string') throw new Error('invalid scan report');
  if (typeof parsed['rows'] !== 'number' || typeof parsed['sha256'] !== 'string') throw new Error('invalid scan report');
  if (!isRecord(parsed['checkedRange']) || !isRecord(parsed['findings'])) throw new Error('invalid scan report');
  const range = parsed['checkedRange'];
  if (typeof range['from'] !== 'string' || typeof range['to'] !== 'string') throw new Error('invalid scan report');
  const findings: Record<string, number> = {};
  for (const [key, value] of Object.entries(parsed['findings'])) {
    if (typeof value !== 'number') throw new Error('invalid scan report');
    findings[key] = value;
  }
  return {
    kind: parsed['kind'],
    version: parsed['version'],
    rows: parsed['rows'],
    checkedRange: { from: range['from'], to: range['to'] },
    sha256: parsed['sha256'],
    findings,
  };
};

export function reportsEqual(a: ScanReport, b: ScanReport): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

export function assertRealPoolReport(report: ScanReport, source: PoolSource): void {
  if (report.kind !== 'real') throw new Error('real pool required');
  if (report.version !== source.version) throw new Error('pool version mismatch');
  if (report.rows !== source.rows) throw new Error('pool row count mismatch');
  if (report.sha256 !== source.sha256) throw new Error('pool hash mismatch');
}

const listFiles = (dir: string, acc: string[] = []): string[] => {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    const stat = lstatSync(path);
    if (stat.isSymbolicLink()) throw new Error('symlink in output');
    if (stat.isDirectory()) listFiles(path, acc);
    else acc.push(path);
  }
  return acc;
};

export function checkEntrySize(distDir: string): { file: string; bytes: number } {
  const htmlPath = join(distDir, 'index.html');
  if (!existsSync(htmlPath)) throw new Error('missing output file');
  const html = readFileSync(htmlPath, 'utf8');
  const found = [...html.matchAll(ENTRY_SCRIPT)].map(match => match[1] ?? match[2]).filter((src): src is string => src !== undefined);
  if (found.length !== 1) throw new Error('entry script missing or duplicated');
  const src = found[0];
  if (src === undefined) throw new Error('entry script missing or duplicated');
  const file = join(distDir, src.slice(1));
  if (!existsSync(file) || !statSync(file).isFile()) throw new Error('missing output file');
  const bytes = statSync(file).size;
  if (bytes > ENTRY_BYTE_CAP) throw new Error('entry exceeds size cap');
  return { file: src, bytes };
}

export function checkOutputContents(distDir: string): void {
  if (!existsSync(join(distDir, 'index.html')) || !existsSync(join(distDir, 'sw.js')) || !existsSync(join(distDir, 'pool.json'))) {
    throw new Error('missing output file');
  }
  const poolRaw: unknown = JSON.parse(readFileSync(join(distDir, 'pool.json'), 'utf8'));
  if (!isRecord(poolRaw)) throw new Error('invalid output pool');
  const allowed = new Set<string>(['index.html', 'sw.js', 'pool.json', ...STATIC_FILES]);
  if (Array.isArray(poolRaw['shards'])) {
    for (const shard of poolRaw['shards']) {
      if (typeof shard !== 'string' || !SHARD_NAME.test(shard)) throw new Error('unexpected output file');
      allowed.add(shard);
    }
  }
  const files = listFiles(distDir);
  for (const path of files) {
    const rel = relative(distDir, path).split(sep).join('/');
    if (rel.endsWith('.map') || rel === 'pool-scan.json' || rel === 'vercel.json') throw new Error('unexpected output file');
    if (rel.startsWith('assets/')) {
      if (!(rel.endsWith('.js') || rel.endsWith('.css') || rel.endsWith('.woff2'))) throw new Error('unexpected output file');
      continue;
    }
    if (!allowed.has(rel)) throw new Error('unexpected output file');
  }
  for (const name of allowed) {
    if (name === 'index.html' || name === 'sw.js' || name === 'pool.json' || SHARD_NAME.test(name)) {
      if (!existsSync(join(distDir, name))) throw new Error('missing output file');
    }
  }
}

const removeDist = (webRoot: string): void => {
  rmSync(join(webRoot, 'dist'), { recursive: true, force: true });
};

const runScan = (
  spawn: SpawnLike,
  webRoot: string,
  env: NodeJS.ProcessEnv,
  poolPath: string,
): ScanReport => {
  const result = spawn(process.execPath, ['scripts/prepare-pool.ts'], {
    cwd: webRoot,
    env: childEnv(env, poolPath, true),
    encoding: 'utf8',
  });
  if (!spawnOk(result)) throw new Error('scan failed');
  return parseReport(result.stdout);
};

export async function checkBuiltOutput(options: {
  webRoot?: string;
  repoRoot?: string;
  env?: NodeJS.ProcessEnv;
  spawn?: SpawnLike;
  inputReport?: ScanReport;
  realPool?: boolean;
}): Promise<ScanReport> {
  const webRoot = options.webRoot ?? WEB_ROOT;
  const repoRoot = options.repoRoot ?? REPO_ROOT;
  const env = options.env ?? process.env;
  const spawn = options.spawn ?? spawnSync;
  const distDir = join(webRoot, 'dist');
  const outputReport = runScan(spawn, webRoot, env, join(distDir, 'pool.json'));
  const inputReport = options.inputReport ?? parseReport(JSON.stringify(JSON.parse(readFileSync(join(webRoot, 'pool-scan.json'), 'utf8'))));
  if (!reportsEqual(inputReport, outputReport)) throw new Error('output report mismatch');
  const realPool = options.realPool ?? outputReport.kind === 'real';
  const leakFlag = realPool ? '--deployment' : '--deployment-synthetic';
  const leak = spawn(process.execPath, [join(repoRoot, 'scripts/ci-client-leak.mjs'), distDir, leakFlag], {
    cwd: repoRoot,
    env: childEnv(env, join(distDir, 'pool.json'), false),
    encoding: 'utf8',
  });
  if (!spawnOk(leak)) throw new Error('leak check failed');
  const entry = checkEntrySize(distDir);
  console.log(`${entry.file} ${entry.bytes}`);
  checkOutputContents(distDir);
  return outputReport;
}

export async function runDeployBuild(options: DeployOptions = {}): Promise<number> {
  const env = options.env ?? process.env;
  const argv = options.argv ?? process.argv.slice(2);
  const fetchImpl = options.fetchImpl ?? fetch;
  const spawn = options.spawn ?? spawnSync;
  const webRoot = options.webRoot ?? WEB_ROOT;
  const repoRoot = options.repoRoot ?? REPO_ROOT;
  const distDir = join(webRoot, 'dist');
  let step = 'prepare';
  let tempDir: string | undefined;
  const fail = (name: string): number => {
    console.error(name);
    removeDist(webRoot);
    return 1;
  };
  try {
    rmSync(distDir, { recursive: true, force: true });
    rmSync(join(webRoot, 'pool-scan.json'), { force: true });
    if (argv.includes('--check-output')) {
      step = 'output pool privacy scan';
      await checkBuiltOutput({ webRoot, repoRoot, env, spawn });
      return 0;
    }
    step = 'data source';
    const selected = selectPoolSource(env, argv);
    if (!selected.ok) {
      console.error(selected.reason);
      return fail(step);
    }
    let poolPath = SAMPLE_POOL;
    if (selected.mode === 'real') {
      step = 'download';
      tempDir = mkdtempSync(join(tmpdir(), 'kanithanj-pool-'));
      const source = readPoolSource(join(webRoot, 'pool-source.json'));
      const downloaded = await downloadPublishedPool(source.url, tempDir, fetchImpl);
      if (poolSha256(downloaded.pool) !== source.sha256) throw new Error('pool hash mismatch');
      if (downloaded.pool.version !== source.version) throw new Error('pool version mismatch');
      if (downloaded.pool.rows.length !== source.rows) throw new Error('pool row count mismatch');
      poolPath = downloaded.path;
    }
    step = 'input privacy scan';
    const inputReport = runScan(spawn, webRoot, env, poolPath);
    if (selected.mode === 'real') assertRealPoolReport(inputReport, readPoolSource(join(webRoot, 'pool-source.json')));
    if (selected.mode === 'synthetic' && inputReport.kind !== 'synthetic') throw new Error('synthetic pool required');
    step = 'build';
    const tokens = spawn(process.execPath, ['scripts/tokens-css.ts'], {
      cwd: webRoot,
      env: childEnv(env, poolPath, false),
      encoding: 'utf8',
      stdio: 'inherit',
    });
    if (!spawnOk(tokens)) throw new Error('tokens failed');
    const prepared = spawn(process.execPath, ['scripts/prepare-pool.ts'], {
      cwd: webRoot,
      env: childEnv(env, poolPath, false),
      encoding: 'utf8',
      stdio: 'inherit',
    });
    if (!spawnOk(prepared)) throw new Error('prepare failed');
    const tscBin = join(webRoot, 'node_modules/typescript/bin/tsc');
    const tsc = spawn(process.execPath, [tscBin, '--noEmit'], {
      cwd: webRoot,
      env: childEnv(env, poolPath, false),
      encoding: 'utf8',
      stdio: 'inherit',
    });
    if (!spawnOk(tsc)) throw new Error('tsc failed');
    const viteBin = join(webRoot, 'node_modules/vite/bin/vite.js');
    const vite = spawn(process.execPath, [viteBin, 'build'], {
      cwd: webRoot,
      env: childEnv(env, poolPath, false),
      encoding: 'utf8',
      stdio: 'inherit',
    });
    if (!spawnOk(vite)) throw new Error('vite failed');
    step = 'output pool privacy scan';
    const outputReport = runScan(spawn, webRoot, env, join(distDir, 'pool.json'));
    if (!reportsEqual(inputReport, outputReport)) throw new Error('output report mismatch');
    step = 'fixture and private-content leak check';
    const leakFlag = selected.mode === 'real' ? '--deployment' : '--deployment-synthetic';
    const leak = spawn(process.execPath, [join(repoRoot, 'scripts/ci-client-leak.mjs'), distDir, leakFlag], {
      cwd: repoRoot,
      env: childEnv(env, poolPath, false),
      encoding: 'utf8',
    });
    if (!spawnOk(leak)) {
      if (leak.stdout) process.stdout.write(leak.stdout);
      if (leak.stderr) process.stderr.write(leak.stderr);
      throw new Error('leak check failed');
    }
    if (leak.stdout) process.stdout.write(leak.stdout);
    step = 'entry size';
    const entry = checkEntrySize(distDir);
    console.log(`${entry.file} ${entry.bytes}`);
    step = 'output contents';
    checkOutputContents(distDir);
    console.log(`pool sha256 ${outputReport.sha256}`);
    return 0;
  } catch {
    return fail(step);
  } finally {
    if (tempDir !== undefined) rmSync(tempDir, { recursive: true, force: true });
  }
}

const isDirectRun = (): boolean => {
  const entry = process.argv[1];
  if (entry === undefined) return false;
  return resolve(entry) === fileURLToPath(import.meta.url);
};

if (isDirectRun()) {
  const code = await runDeployBuild();
  process.exit(code);
}
