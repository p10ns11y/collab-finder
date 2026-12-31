import { expect, test, type Page } from '@playwright/test';
import { findUnallowlistedInText, loadCopyAllowlist } from '../check/copy-phrases.ts';

const DESCRIPTION = 'Senior backend engineer, Go and Postgres, distributed systems';
const ISO_DATE = /\b\d{4}-\d{2}-\d{2}\b/;

const VIEWPORTS: ReadonlyArray<{ name: string; width: number; height: number }> = [
  { name: 'desktop-1440', width: 1440, height: 900 },
  { name: 'mobile-390', width: 390, height: 844 },
  { name: 'landscape-844x390', width: 844, height: 390 },
];

const allowlist = loadCopyAllowlist();

async function collectVisibleText(page: Page): Promise<ReadonlyArray<string>> {
  return page.evaluate(() => {
    const chunks: string[] = [];
    if (document.title) chunks.push(document.title);
    const bodyText = document.body?.innerText ?? '';
    if (bodyText) chunks.push(bodyText);
    for (const el of document.querySelectorAll('[aria-label], [title]')) {
      const htmlEl = el as HTMLElement;
      const style = getComputedStyle(htmlEl);
      if (style.display === 'none' || style.visibility === 'hidden') continue;
      const aria = el.getAttribute('aria-label');
      if (aria) chunks.push(aria);
      const title = el.getAttribute('title');
      if (title) chunks.push(title);
    }
    return chunks;
  });
}

async function assertCleanCopy(page: Page, where: string, label: string): Promise<void> {
  const chunks = await collectVisibleText(page);
  const findings = chunks.flatMap(text => findUnallowlistedInText(where, text, allowlist));
  expect(findings, `${label} (${where}) had banned copy`).toEqual([]);
}

async function assertNoHorizontalOverflow(page: Page, label: string): Promise<void> {
  const box = await page.evaluate(() => ({
    scroll: document.documentElement.scrollWidth,
    client: document.documentElement.clientWidth,
  }));
  expect(box.scroll, `${label} horizontal overflow`).toBeLessThanOrEqual(box.client + 1);
}

async function assertTabularHumanDates(page: Page, selector: string, label: string): Promise<void> {
  const count = await page.locator(selector).count();
  if (count === 0) return;
  const info = await page.locator(selector).first().evaluate(el => ({
    text: (el.textContent ?? '').trim(),
    fvn: getComputedStyle(el).fontVariantNumeric,
  }));
  expect(info.text, `${label} should not contain ISO dates`).not.toMatch(ISO_DATE);
  expect(info.fvn, `${label} should use tabular-nums`).toContain('tabular-nums');
}

for (const vp of VIEWPORTS) {
  test(`seed copy check and human dates at ${vp.name} (${vp.width}x${vp.height})`, async ({ page }) => {
    await page.setViewportSize({ width: vp.width, height: vp.height });

    await page.goto('/');
    await expect(page.getByRole('heading', { name: 'What work have you been doing?' })).toBeVisible();
    await assertNoHorizontalOverflow(page, `${vp.name} ask`);
    await assertCleanCopy(page, 'rendered:/', `${vp.name} ask`);
    await assertTabularHumanDates(page, '[data-testid="freshness"]', `${vp.name} freshness`);
    await expect(page.getByTestId('freshness')).toHaveText(/^[\d,]+ engineering roles at [\d,]+ tech companies\.$/);
    const footer = page.locator('footer');
    await expect(footer).toContainText('Postings belong to the employers. Check the posting before you submit.');
    await expect(footer.getByRole('link', { name: 'Where postings come from' })).toHaveAttribute('href', '/privacy');

    await page.getByTestId('free-text').fill(DESCRIPTION);
    await page.getByTestId('find-roles').click();
    await expect(page.getByTestId('results')).toBeVisible();
    await expect(page.getByTestId('not-checked')).toHaveCount(0);
    await assertNoHorizontalOverflow(page, `${vp.name} results`);
    await assertCleanCopy(page, 'rendered:/', `${vp.name} results`);
    await assertTabularHumanDates(page, '[data-testid="move-meta"]', `${vp.name} move-meta`);
    await assertTabularHumanDates(page, '[data-testid="stale-warning"]', `${vp.name} stale-warning`);

    const bodyResults = await page.locator('body').innerText();
    expect(bodyResults, `${vp.name} results must not show ISO dates`).not.toMatch(ISO_DATE);

    await page.getByTestId('role-open').first().click();
    const detail = page.getByTestId('role-detail');
    await expect(detail).toBeVisible();
    await expect(detail.getByRole('heading', { name: 'Fit, gaps and next step' })).toBeVisible();
    await expect(detail.getByRole('link', { name: 'Open the posting ↗' })).toBeVisible();
    await expect(detail.getByTestId('trace-details')).toHaveCount(0);
    await expect(page.getByTestId('not-checked')).toHaveCount(0);
    await assertNoHorizontalOverflow(page, `${vp.name} open-move`);
    await assertCleanCopy(page, 'rendered:/', `${vp.name} open-move`);

    await page.getByTestId('prepare-pack').click();
    await page.getByTestId('review-pack').click();
    await page.getByTestId('approve-confirm').click();
    await expect(page.getByTestId('handoff-box')).toBeVisible();
    await expect(page.getByTestId('handoff-box')).toContainText('Pack approved. Your move:');
    await assertCleanCopy(page, 'rendered:/', `${vp.name} approved-pack`);

    await page.getByTestId('record-person-word').click();
    await page.getByTestId('no-confirm').click();
    await page.getByTestId('tracking-opt-in').click();
    await expect(page.getByTestId('tracked-list')).toBeVisible();
    await expect(page.getByTestId('tracked-list')).toContainText('Check before you apply');
    await expect(page.getByTestId('tracked-list')).not.toContainText('needsCheck');
    await assertCleanCopy(page, 'rendered:/', `${vp.name} tracked-needs-check`);
    await page.getByTestId('tracking-delete').click();

    await page.getByTestId('change-direction').click();
    await page.getByTestId('free-text').fill('Registered nurse with 8 years in intensive care');
    await page.getByTestId('find-roles').click();
    await expect(page.getByTestId('alternatives-panel')).toBeVisible();
    await assertCleanCopy(page, 'rendered:/', `${vp.name} alternatives-panel`);
    await page.getByTestId('role-open').first().click();
    await expect(page.getByTestId('role-detail').getByTestId('fit-empty')).toHaveText('No clear overlap with your words yet.');
    await assertCleanCopy(page, 'rendered:/', `${vp.name} alternatives-empty-fit`);

    await page.goto('/?all');
    await expect(page.getByRole('button', { name: 'Find roles' })).toBeEnabled();
    await assertCleanCopy(page, 'rendered:/?all', `${vp.name} all-ask`);
    await page.getByLabel('About you').fill(DESCRIPTION);
    await page.getByTestId('find-roles').click();
    await expect(page.getByTestId('results')).toBeVisible();
    await assertCleanCopy(page, 'rendered:/?all', `${vp.name} all-results`);
    await assertTabularHumanDates(page, '[data-testid="stale-banner"]', `${vp.name} all-stale-banner`);
    const allResultsText = await page.locator('body').innerText();
    expect(allResultsText, `${vp.name} ?all results must not show ISO dates`).not.toMatch(ISO_DATE);

    await page.goto('/compare');
    await expect(page.getByTestId('compare-page')).toBeVisible();
    await assertCleanCopy(page, 'rendered:/compare', `${vp.name} compare`);
  });
}
