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
    close: () => new Promise<void>((resolve, reject) => {
      server.closeAllConnections();
      server.close(err => err ? reject(err) : resolve());
    }),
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

test('a visit with no typed input stays on the current build until Reload', async ({ page }) => {
  const site = await serve();
  let loads = 0;
  page.on('load', () => { loads += 1; });
  try {
    await page.goto(site.origin);
    await readyWorker(page);
    await expect(page.locator('#build-marker')).toHaveText('build-a');
    site.useB();
    await triggerUpdate(page);
    await expect(page.locator('#sw-refresh')).toHaveCount(1, { timeout: 8000 });
    await expect(page.locator('#sw-refresh')).toHaveText(/A new version is ready\./);
    await expect(page.getByRole('button', { name: 'Reload' })).toBeVisible();
    await page.waitForTimeout(800);
    await expect(page.locator('#build-marker')).toHaveText('build-a');
    expect(loads).toBe(1);
  } finally {
    await site.close();
  }
});

const overlaps = (a: { x: number; y: number; width: number; height: number }, b: { x: number; y: number; width: number; height: number }) =>
  a.x < b.x + b.width && a.x + a.width > b.x && a.y < b.y + b.height && a.y + a.height > b.y;

test('the update notice stays quiet, clear of the opened move and inputs, and off focus', async ({ page }) => {
  const site = await serve();
  try {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(site.origin);
    await readyWorker(page);
    const field = page.getByTestId('free-text');
    await field.click();
    await expect(field).toBeFocused();
    site.useB();
    await triggerUpdate(page);
    const notice = page.locator('#sw-refresh');
    await expect(notice).toHaveCount(1, { timeout: 8000 });
    await expect(notice).not.toHaveAttribute('aria-modal', 'true');
    await expect(notice).not.toHaveAttribute('role', 'dialog');
    await expect(field).toBeFocused();
    const reload = page.getByRole('button', { name: 'Reload' });
    const target = await reload.boundingBox();
    expect(target?.height ?? 0).toBeGreaterThanOrEqual(44);
    expect(target?.width ?? 0).toBeGreaterThanOrEqual(44);
    await field.fill('Senior software engineer, TypeScript and Rust, nine years building product systems.');
    await page.getByTestId('find-roles').click();
    await expect(page.getByTestId('direction-sentence')).toBeVisible();
    await page.getByTestId('role-open').first().click();
    const opened = page.locator('article').filter({ has: page.getByTestId('role-detail') }).first();
    await expect(opened).toBeVisible();
    await opened.scrollIntoViewIfNeeded();
    const noticeBox = await notice.boundingBox();
    const openedBox = await opened.boundingBox();
    expect(noticeBox).toBeTruthy();
    expect(openedBox).toBeTruthy();
    expect(overlaps(noticeBox!, openedBox!)).toBe(false);
    const inputs = page.locator('input, textarea');
    const count = await inputs.count();
    expect(count).toBeGreaterThan(0);
    for (let i = 0; i < count; i += 1) {
      const box = await inputs.nth(i).boundingBox();
      if (!box) continue;
      expect(overlaps(noticeBox!, box)).toBe(false);
    }
    await page.locator('body').click({ position: { x: 1, y: 1 } });
    for (let hop = 0; hop < 30; hop += 1) {
      if (await reload.evaluate(node => node === document.activeElement)) break;
      await page.keyboard.press('Tab');
    }
    await expect(reload).toBeFocused();
  } finally {
    await site.close();
  }
});

const boxOf = async (page: Page, selector: string) => page.locator(selector).evaluate(node => {
  const box = node.getBoundingClientRect();
  return { x: box.x, y: box.y, width: box.width, height: box.height };
});

test('the update notice does not move the opened job or the inputs', async ({ page }) => {
  const sizes: ReadonlyArray<[number, number]> = [[280, 700], [320, 700], [390, 844], [1280, 800]];
  for (const [width, height] of sizes) {
    const site = await serve();
    try {
      await page.setViewportSize({ width, height });
      await page.goto(site.origin);
      await readyWorker(page);
      await page.getByTestId('free-text').fill('Senior software engineer, TypeScript and Rust, nine years building product systems.');
      await page.getByTestId('find-roles').click();
      await expect(page.getByTestId('direction-sentence')).toBeVisible();
      await page.getByTestId('role-open').first().click();
      const opened = page.locator('article').filter({ has: page.getByTestId('role-detail') }).first();
      await expect(opened).toBeVisible();
      const moveId = await opened.getAttribute('data-move-id');
      const beforeMove = await boxOf(page, `[data-move-id="${moveId}"]`);
      const input = page.locator(`[data-move-id="${moveId}"] input, [data-move-id="${moveId}"] textarea`).first();
      await expect(input).toBeVisible();
      const beforeInput = await input.evaluate(node => {
        const box = node.getBoundingClientRect();
        return { x: box.x, y: box.y, width: box.width, height: box.height };
      });
      await page.evaluate(() => {
        const bag = window as unknown as { shift: number };
        bag.shift = 0;
        new PerformanceObserver(list => {
          for (const entry of list.getEntries()) {
            const item = entry as PerformanceEntry & { value: number; hadRecentInput: boolean };
            if (!item.hadRecentInput) bag.shift += item.value;
          }
        }).observe({ type: 'layout-shift' });
      });
      site.useB();
      await triggerUpdate(page);
      await expect(page.locator('[data-column="header"] #sw-refresh')).toHaveCount(1, { timeout: 8000 });
      await expect(page.locator('#sw-refresh [role="status"]')).toHaveText('A new version is ready.');
      await page.waitForTimeout(300);
      expect(await boxOf(page, `[data-move-id="${moveId}"]`)).toEqual(beforeMove);
      expect(await input.evaluate(node => {
        const box = node.getBoundingClientRect();
        return { x: box.x, y: box.y, width: box.width, height: box.height };
      })).toEqual(beforeInput);
      expect(await page.evaluate(() => (window as unknown as { shift: number }).shift)).toBe(0);
    } finally {
      await site.close();
    }
  }
});

test('the header notice fits beside the logo at the review sizes', async ({ page }) => {
  const site = await serve();
  const sizes: ReadonlyArray<[number, number]> = [[390, 844], [320, 700], [280, 700], [844, 390], [1280, 800], [640, 400]];
  try {
    await page.goto(site.origin);
    await readyWorker(page);
    for (const [width, height] of [[280, 700], [320, 700]] as const) {
      await page.setViewportSize({ width, height });
      const links = page.locator('[data-column="header"] [data-sw-links]');
      await expect(links).toBeVisible();
      await expect(links.getByRole('link', { name: 'Show all options' })).toBeVisible();
      await expect(links.getByRole('link', { name: 'Privacy and terms' })).toBeVisible();
      await expect(page.locator('#sw-refresh')).toHaveCount(0);
      const logoBox = await page.getByRole('heading', { name: 'kanithanj.ai' }).boundingBox();
      const linksBox = await links.boundingBox();
      const freshBox = await page.getByTestId('freshness').boundingBox();
      expect(logoBox && linksBox && freshBox).toBeTruthy();
      expect(linksBox!.y).toBeGreaterThanOrEqual(logoBox!.y + logoBox!.height - 1);
      expect(linksBox!.y + linksBox!.height).toBeLessThanOrEqual(freshBox!.y + 1);
      expect(linksBox!.height).toBeGreaterThanOrEqual(44);
      expect(linksBox!.height).toBeLessThanOrEqual(45);
      expect(freshBox!.y - (logoBox!.y + logoBox!.height)).toBeLessThanOrEqual(linksBox!.height + 16);
    }
    site.useB();
    await triggerUpdate(page);
    await expect(page.locator('#sw-refresh')).toHaveCount(1, { timeout: 8000 });
    for (const [width, height] of sizes) {
      await page.setViewportSize({ width, height });
      const header = page.locator('[data-column="header"]');
      const notice = page.locator('#sw-refresh');
      await expect(notice).toBeVisible();
      const headerBox = await header.boundingBox();
      const noticeBox = await notice.boundingBox();
      const logoBox = await page.getByRole('heading', { name: 'kanithanj.ai' }).boundingBox();
      expect(headerBox && noticeBox && logoBox).toBeTruthy();
      expect(noticeBox!.y).toBeGreaterThanOrEqual(headerBox!.y - 1);
      expect(noticeBox!.y + noticeBox!.height).toBeLessThanOrEqual(headerBox!.y + headerBox!.height + 1);
      if (width >= 390) expect(noticeBox!.x).toBeGreaterThanOrEqual(logoBox!.x + logoBox!.width - 1);
      else expect(noticeBox!.y).toBeGreaterThanOrEqual(logoBox!.y + logoBox!.height - 1);
      expect(noticeBox!.x).toBeGreaterThanOrEqual(headerBox!.x - 1);
      expect(noticeBox!.x + noticeBox!.width).toBeLessThanOrEqual(headerBox!.x + headerBox!.width + 1);
      expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(1);
    }
  } finally {
    await site.close();
  }
});

test('typing before load finishes stays put across a worker update', async ({ page }) => {
  const site = await serve();
  try {
    await page.goto(site.origin, { waitUntil: 'commit' });
    await page.getByTestId('free-text').fill(TYPED);
    await page.waitForLoadState('load');
    await readyWorker(page);
    site.useB();
    await triggerUpdate(page);
    await expect(page.locator('#sw-refresh')).toHaveCount(1, { timeout: 8000 });
    await expect(page.locator('#build-marker')).toHaveText('build-a');
    await expect(page.getByTestId('free-text')).toHaveValue(TYPED);
  } finally {
    await site.close();
  }
});

test('the next navigation loads the new page and leaves the worker waiting', async ({ page }) => {
  const site = await serve();
  try {
    await page.goto(site.origin);
    await readyWorker(page);
    site.useB();
    await triggerUpdate(page);
    await expect(page.locator('#sw-refresh')).toHaveCount(1, { timeout: 8000 });
    await expect(page.locator('#build-marker')).toHaveText('build-a');
    await page.goto(`${site.origin}/privacy`);
    await page.goto(site.origin);
    await expect(page.locator('#build-marker')).toHaveText('build-b');
    await expect(page.locator('#sw-refresh')).toHaveCount(1);
    expect(await page.evaluate(async () => {
      const reg = await navigator.serviceWorker.getRegistration();
      return reg?.waiting?.state ?? null;
    })).toBe('installed');
  } finally {
    await site.close();
  }
});

test('Reload restores the words, place, opened job and approved pack', async ({ page }) => {
  const site = await serve();
  try {
    await page.goto(site.origin);
    await readyWorker(page);
    await page.getByTestId('free-text').fill('Senior software engineer, TypeScript and Rust, nine years building product systems.');
    await page.getByTestId('find-roles').click();
    await expect(page.getByTestId('direction-sentence')).toBeVisible();
    await page.getByTestId('about-me-trigger').click();
    await page.getByTestId('about-cities').fill('Stockholm');
    await page.getByTestId('about-work-rights').fill('European Union');
    await page.getByTestId('about-show-results').click();
    const first = page.getByTestId('best-roles').locator('article[data-move-kind="listing"]').first();
    const moveId = await first.getAttribute('data-move-id');
    expect(moveId).toBeTruthy();
    await first.getByTestId('role-open').click();
    await page.getByTestId('prepare-pack').click();
    await expect(page.getByTestId('direction-pack')).toBeVisible();
    await page.getByTestId('review-pack').click();
    await page.getByTestId('approve-confirm').click();
    await expect(page.getByTestId('handoff-box')).toBeVisible();
    site.useB();
    await triggerUpdate(page);
    await expect(page.locator('#sw-refresh')).toHaveCount(1, { timeout: 8000 });
    await expect(page.locator('#build-marker')).toHaveText('build-a');
    await page.getByRole('button', { name: 'Reload' }).click();
    await expect(page.locator('#build-marker')).toHaveText('build-b', { timeout: 15000 });
    await expect(page.getByTestId('direction-sentence')).toBeVisible();
    await page.getByTestId('about-me-trigger').click();
    await expect(page.getByTestId('about-cities')).toHaveValue('Stockholm');
    await page.getByTestId('about-show-results').click();
    await expect(page.locator(`[data-move-id="${moveId}"]`).getByTestId('role-detail')).toBeVisible();
    await expect(page.getByTestId('handoff-box')).toBeVisible();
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
