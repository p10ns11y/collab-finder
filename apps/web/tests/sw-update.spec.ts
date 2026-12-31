import { expect, test, type Page } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { createServer, type IncomingMessage, type ServerResponse } from 'node:http';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { extname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const dist = fileURLToPath(new URL('../dist/', import.meta.url));
const repoRoot = fileURLToPath(new URL('../../..', import.meta.url));
const work = mkdtempSync(join(tmpdir(), 'sw-update-'));
const TYPED = 'typed role for the update check';
const MERGE_166 = '98f1eb2';

const mime: Record<string, string> = {
  '.css': 'text/css',
  '.html': 'text/html',
  '.js': 'text/javascript',
  '.json': 'application/json',
  '.svg': 'image/svg+xml',
  '.txt': 'text/plain',
};

const stampBuild = (dir: string, build: string, marker: string) => {
  const sw = readFileSync(join(dir, 'sw.js'), 'utf8').replace(/const CACHE = '[^']+'/, `const CACHE = '${build}'`);
  writeFileSync(join(dir, 'sw.js'), sw);
  const html = readFileSync(join(dir, 'index.html'), 'utf8')
    .replace(/<meta name="kanithanj-build" content="[^"]*" \/>/, `<meta name="kanithanj-build" content="${build}" />`)
    .replace('</body>', `<p id="build-marker">${marker}</p></body>`);
  writeFileSync(join(dir, 'index.html'), html);
};

const ensureCommit = (sha: string) => {
  const present = () => {
    try {
      execFileSync('git', ['cat-file', '-e', `${sha}^{commit}`], { cwd: repoRoot, stdio: 'ignore' });
      return true;
    } catch {
      return false;
    }
  };
  if (present()) return;
  const shallow = execFileSync('git', ['rev-parse', '--is-shallow-repository'], { cwd: repoRoot, encoding: 'utf8' }).trim() === 'true';
  if (shallow) execFileSync('git', ['fetch', '--unshallow', 'origin'], { cwd: repoRoot, stdio: 'inherit' });
  else execFileSync('git', ['fetch', 'origin', sha], { cwd: repoRoot, stdio: 'inherit' });
  if (!present()) throw new Error(`missing ${sha}`);
};

const build166 = () => {
  ensureCommit(MERGE_166);
  const tree = mkdtempSync(join(tmpdir(), 'sw-166-'));
  execFileSync('git', ['worktree', 'add', '--detach', tree, MERGE_166], { cwd: repoRoot, stdio: 'inherit' });
  try {
    for (const rel of ['node_modules', 'apps/web/node_modules', 'packages/core/node_modules']) {
      const from = join(repoRoot, rel);
      const to = join(tree, rel);
      if (existsSync(from) && !existsSync(to)) symlinkSync(from, to);
    }
    execFileSync('pnpm', ['--filter', '@kanithanj/web', 'build'], { cwd: tree, stdio: 'inherit' });
    cpSync(join(tree, 'apps/web/dist'), join(work, '166'), { recursive: true });
  } finally {
    execFileSync('git', ['worktree', 'remove', '--force', tree], { cwd: repoRoot, stdio: 'inherit' });
  }
};

const prepareBuilds = () => {
  rmSync(work, { recursive: true, force: true });
  mkdirSync(work, { recursive: true });
  cpSync(dist, join(work, 'a'), { recursive: true });
  cpSync(dist, join(work, 'b'), { recursive: true });
  stampBuild(join(work, 'a'), 'kanithanj-v2-build-a', 'build-a');
  stampBuild(join(work, 'b'), 'kanithanj-v2-build-b', 'build-b');
  build166();
  stampBuild(join(work, '166'), 'kanithanj-v2-build-166', 'build-166');
};

const serve = async (from: 'a' | '166' = 'a') => {
  let root = join(work, from);
  const server = createServer((req: IncomingMessage, res: ServerResponse) => {
    const path = decodeURIComponent((req.url ?? '/').split('?')[0] ?? '/');
    const bare = path === '/' ? 'index.html' : path.replace(/^\/+/, '');
    const file = existsSync(join(root, bare)) ? bare : existsSync(join(root, `${bare}.html`)) ? `${bare}.html` : bare;
    const full = join(root, file);
    if (!full.startsWith(root) || !existsSync(full)) {
      res.statusCode = 404;
      res.end('missing');
      return;
    }
    res.setHeader('content-type', mime[extname(full)] ?? 'application/octet-stream');
    if (file === 'sw.js') res.setHeader('cache-control', 'no-cache');
    res.end(readFileSync(full));
  });
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('no port');
  return {
    origin: `http://127.0.0.1:${address.port}`,
    useB: () => { root = join(work, 'b'); },
    close: () => new Promise<void>((resolve, reject) => server.close(err => err ? reject(err) : resolve())),
  };
};

const readyWorker = async (page: Page) => {
  await page.waitForFunction(() => navigator.serviceWorker.controller !== null);
  await page.evaluate(async () => { await navigator.serviceWorker.ready; });
};

const triggerUpdate = async (page: Page) => {
  await page.evaluate(async () => {
    const reg = await navigator.serviceWorker.getRegistration();
    await reg?.update();
  });
};

const workerState = async (page: Page) => page.evaluate(async () => {
  const reg = await navigator.serviceWorker.getRegistration();
  return {
    controller: navigator.serviceWorker.controller?.state ?? null,
    active: reg?.active?.state ?? null,
  };
});

test.beforeAll(() => {
  test.setTimeout(180_000);
  prepareBuilds();
});
test.afterAll(() => { rmSync(work, { recursive: true, force: true }); });

test('typed input stays put across a worker update and the page stays responsive', async ({ page }) => {
  const site = await serve();
  try {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto(site.origin);
    await readyWorker(page);
    await page.getByTestId('free-text').fill(TYPED);
    site.useB();
    await triggerUpdate(page);
    await expect(page.locator('#sw-refresh')).toHaveCount(1, { timeout: 8000 });
    await page.waitForTimeout(800);
    await expect(page.locator('#build-marker')).toHaveText('build-a');
    await expect(page.getByTestId('free-text')).toHaveValue(TYPED);
    await expect(page.locator('#sw-refresh')).toHaveCount(1);
    expect(await page.evaluate(() => 1 + 1)).toBe(2);
    await page.getByText('Paste a link or add your own move (optional)').click({ timeout: 2000 });
    await expect.poll(async () => workerState(page), { timeout: 4000 }).toEqual({ controller: 'activated', active: 'activated' });
    await page.setViewportSize({ width: 390, height: 844 });
    expect(await page.evaluate(() => document.readyState)).toBe('complete');
    await expect(page.getByTestId('free-text')).toHaveValue(TYPED);
  } finally {
    await site.close();
  }
});

test('a visit with no typed input lands on the next build after one reload', async ({ page }) => {
  const site = await serve();
  let loads = 0;
  page.on('load', () => { loads += 1; });
  try {
    await page.goto(site.origin);
    await readyWorker(page);
    await expect(page.locator('#build-marker')).toHaveText('build-a');
    site.useB();
    await triggerUpdate(page);
    await expect(page.locator('#build-marker')).toHaveText('build-b', { timeout: 15000 });
    expect(loads).toBeLessThanOrEqual(2);
    await expect.poll(async () => workerState(page), { timeout: 4000 }).toEqual({ controller: 'activated', active: 'activated' });
  } finally {
    await site.close();
  }
});

test('upgrade from the #166 build keeps typed text and shows the Refresh notice once', async ({ page }) => {
  const site = await serve('166');
  try {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto(site.origin);
    await readyWorker(page);
    await expect(page.locator('#build-marker')).toHaveText('build-166');
    await page.getByTestId('free-text').fill(TYPED);
    site.useB();
    await triggerUpdate(page);
    await expect(page.locator('#sw-refresh')).toHaveCount(1, { timeout: 8000 });
    await page.waitForTimeout(800);
    await expect(page.locator('#build-marker')).toHaveText('build-166');
    await expect(page.getByTestId('free-text')).toHaveValue(TYPED);
    await expect(page.locator('#sw-refresh')).toHaveCount(1);
    expect(await page.evaluate(() => 1 + 1)).toBe(2);
    await page.getByText('Paste a link or add your own move (optional)').click({ timeout: 2000 });
    await expect.poll(async () => workerState(page), { timeout: 4000 }).toEqual({ controller: 'activated', active: 'activated' });
    await page.setViewportSize({ width: 390, height: 844 });
    expect(await page.evaluate(() => document.readyState)).toBe('complete');
    await expect(page.getByTestId('free-text')).toHaveValue(TYPED);
    await expect(page.locator('#sw-refresh')).toHaveCount(1);
  } finally {
    await site.close();
  }
});

test('upgrade from the #166 build with no typed input lands on the new build after one reload', async ({ page }) => {
  const site = await serve('166');
  let loads = 0;
  page.on('load', () => { loads += 1; });
  try {
    await page.goto(site.origin);
    await readyWorker(page);
    await expect(page.locator('#build-marker')).toHaveText('build-166');
    site.useB();
    await triggerUpdate(page);
    await expect(page.locator('#build-marker')).toHaveText('build-b', { timeout: 15000 });
    expect(loads).toBeLessThanOrEqual(2);
    await expect.poll(async () => workerState(page), { timeout: 4000 }).toEqual({ controller: 'activated', active: 'activated' });
  } finally {
    await site.close();
  }
});
