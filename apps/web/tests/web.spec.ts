import { expect, test, type Request } from '@playwright/test';
import { companyCount, parsePool } from '../../../packages/core/src/index.ts';

const MARKER = 'quokkazebra';

const carries = (r: Request, needle: string) => {
  const enc = encodeURIComponent(needle);
  const body = r.postData() ?? '';
  const headers = Object.values(r.headers()).join('\n');
  return [r.url(), body, headers].some(s => s.includes(needle) || s.includes(enc));
};

test('works offline after the first load', async ({ page, context }) => {
  await page.goto('/');
  await expect(page.getByTestId('free-text')).toBeVisible();
  await page.evaluate(async () => { await navigator.serviceWorker.ready; });
  await page.reload();
  await page.waitForFunction(() => navigator.serviceWorker.controller !== null);
  await context.setOffline(true);
  await page.reload();
  await expect(page.getByTestId('free-text')).toBeVisible();
  await page.getByTestId('free-text').fill('Senior backend engineer, Go and Postgres, distributed systems');
  await page.getByTestId('find-roles').click();
  await expect(page.getByTestId('results')).toBeVisible();
  await context.setOffline(false);
});

test('sources, removal route and privacy page: linked from the footer, no scripts, indexable, axe clean @firefox', async ({ page }) => {
  await page.goto('/');
  const footer = page.locator('footer');
  await expect(footer).toContainText('Greenhouse, Ashby, Lever and Workable');
  await expect(footer.getByRole('link', { name: 'Ask to remove a listing' })).toHaveAttribute('href', 'https://github.com/p10ns11y/kanithanj.ai/issues/new?template=remove-listing.yml');
  await footer.getByRole('link', { name: 'Privacy and terms' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Privacy and terms' })).toBeVisible();
  await expect(page.locator('meta[name="robots"]')).toHaveCount(0);
  expect(await page.locator('script').count()).toBe(0);
  await expect(page.getByRole('link', { name: 'MIT License' })).toBeVisible();
  if (test.info().project.name === 'chromium') {
    const { default: AxeBuilder } = await import('@axe-core/playwright');
    const found = (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze()).violations.map(v => v.id);
    expect(found).toEqual([]);
  }
});

test('scope banner counts unique companies in the loaded pool', async ({ page, request }) => {
  const head = await (await request.get('/pool.json')).json() as { version?: unknown; checkedRange?: unknown; rows?: unknown[]; shards?: string[] };
  const rows = head.shards ? (await Promise.all(head.shards.map(async f => ((await (await request.get(`/${f}`)).json()) as { rows: unknown[] }).rows))).flat() : head.rows;
  const n = companyCount(parsePool({ version: head.version, checkedRange: head.checkedRange, rows })._unsafeUnwrap());
  await page.goto('/');
  await expect(page.getByTestId('free-text')).toBeVisible();
  await expect(page.getByText(`roles at ${n.toLocaleString('en')} tech companies`)).toBeVisible();
});

test.describe('roles load retry', () => {
  test.use({ serviceWorkers: 'block' });
  for (const [name, broken] of [['the first roles fetch fails', 'status'], ['the first roles response does not parse', 'schema']] as const) {
    test(`stale tab: when ${name}, one silent cache-busted retry loads the roles with no error @firefox`, async ({ page }) => {
      const seen: string[] = [];
      let first = true;
      await page.route(/\/pool(-\d+)?\.json(\?.*)?$/, async route => {
        seen.push(new URL(route.request().url()).search);
        if (!first) return route.continue();
        if (broken === 'status') { first = false; return route.fulfill({ status: 503, body: '' }); }
        const res = await route.fetch();
        const body = await res.json() as { rows?: Array<Record<string, unknown>> };
        if (!body.rows) return route.fulfill({ response: res });
        first = false;
        return route.fulfill({ response: res, json: { ...body, rows: body.rows.map(r => ({ ...r, status: 42 })) } });
      });
      await page.goto('/');
      await expect(page.getByTestId('freshness')).toContainText(/[\d,]+ engineering roles at [\d,]+ tech companies/);
      await expect(page.getByText('Could not load the roles')).toHaveCount(0);
      expect(seen[0]).toBe('');
      expect(seen.some(s => /^\?r=\d+$/.test(s))).toBe(true);
      await page.getByTestId('free-text').fill('Senior backend engineer, Go and Postgres, distributed systems');
      await page.getByTestId('find-roles').click();
      await expect(page.getByTestId('results')).toBeVisible();
    });
  }

  test('both attempts failing shows the error once with a working retry button', async ({ page }) => {
    let calls = 0;
    await page.route(/\/pool(-\d+)?\.json(\?.*)?$/, route => { calls += 1; return calls <= 2 ? route.fulfill({ status: 503, body: '' }) : route.continue(); });
    await page.goto('/');
    await expect(page.getByText('Could not load the roles')).toBeVisible();
    expect(calls).toBe(2);
    await page.getByRole('button', { name: 'Try again' }).click();
    await expect(page.getByTestId('freshness')).toContainText(/[\d,]+ engineering roles at [\d,]+ tech companies/);
    await expect(page.getByText('Could not load the roles')).toHaveCount(0);
  });
});

test('second visit: /privacy and /privacy.html load through the installed worker, also offline @firefox', async ({ page, context }) => {
  await page.goto('/');
  await expect(page.getByTestId('free-text')).toBeVisible();
  await page.evaluate(async () => { await navigator.serviceWorker.ready; });
  await page.reload();
  await page.waitForFunction(() => navigator.serviceWorker.controller !== null);
  const heading = page.getByRole('heading', { level: 1, name: 'Privacy and terms' });
  await page.locator('footer').getByRole('link', { name: 'Privacy and terms' }).click();
  await expect(heading).toBeVisible();
  await page.goBack();
  await expect(page.getByTestId('free-text')).toBeVisible();
  for (const path of ['/privacy', '/privacy.html', '/privacy/']) {
    await page.goto(path);
    await expect(heading).toBeVisible();
  }
  await context.setOffline(true);
  await page.goto('/privacy');
  await expect(heading).toBeVisible();
  await page.goto('/');
  await expect(page.getByTestId('free-text')).toBeVisible();
  await context.setOffline(false);
});

test('reveal: one question first, then direction moves, and no request carries the description @firefox', async ({ page }) => {
  const requests: Request[] = [];
  page.on('request', r => requests.push(r));
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'What work have you been doing?' })).toBeVisible();
  await expect(page.getByTestId('results')).toHaveCount(0);
  await expect(page.getByTestId('find-roles')).toBeVisible();
  await page.getByTestId('free-text').fill(`Senior software engineer, Go, Python and Postgres, distributed systems ${MARKER}`);
  await page.getByTestId('find-roles').click();
  await expect(page.getByTestId('results')).toBeVisible();
  await expect(page.getByTestId('best-roles').locator('[data-posting-id]')).toHaveCount(6);
  await page.getByTestId('role-open').first().click();
  await expect(page.getByTestId('next-step')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('show-more')).toBeVisible();
  await page.getByTestId('show-more').click();
  expect(await page.getByTestId('best-roles').locator('[data-posting-id]').count()).toBeGreaterThan(6);
  const stored = await page.evaluate(() => JSON.stringify([Object.entries(localStorage), Object.entries(sessionStorage), document.cookie]));
  expect(stored).not.toContain(MARKER);
  expect(requests.filter(r => carries(r, MARKER) || carries(r, 'Postgres, distributed'))).toHaveLength(0);
});

test('after load, using the results screen makes no network requests', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByTestId('freshness')).toHaveText(/[\d,]+ engineering roles at [\d,]+ tech companies/);
  await page.waitForLoadState('networkidle');
  const after: string[] = [];
  const origin = new URL(page.url()).origin;
  page.on('request', r => { const u = new URL(r.url()); if (!(u.origin === origin && /^\/assets\//.test(u.pathname))) after.push(r.url()); });
  await page.getByTestId('free-text').fill('Senior backend engineer, Go and Postgres, distributed systems');
  await page.getByTestId('find-roles').click();
  await expect(page.getByTestId('results')).toBeVisible();
  await page.getByTestId('role-open').first().click();
  await expect(page.getByTestId('role-detail')).toBeVisible();
  await page.waitForTimeout(500);
  expect(after).toEqual([]);
});

test('reveal respects reduced motion: no animation on revealed parts', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/');
  await page.getByTestId('free-text').fill('Senior backend engineer, Go and Postgres, distributed systems');
  await page.getByTestId('find-roles').click();
  await expect(page.getByTestId('direction-sentence')).toBeVisible();
  expect(await page.getByTestId('direction-sentence').evaluate(e => getComputedStyle(e).animationName)).toBe('none');
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  expect(await page.getByTestId('direction-sentence').evaluate(e => getComputedStyle(e).animationName)).toBe('rise');
});

test.describe('mobile reveal', () => {
  test.use({ viewport: { width: 390, height: 664 }, isMobile: true, hasTouch: true });
  test('the question and Find roles fit above the fold', async ({ page }) => {
    await page.goto('/');
    await expect(page.getByRole('heading', { name: 'What work have you been doing?' })).toBeInViewport({ ratio: 1 });
    await expect(page.getByTestId('find-roles')).toBeInViewport({ ratio: 1 });
  });
});
