import { expect, test, type Page } from '@playwright/test';
import { S1_DESCRIPTION, S1_DESCRIPTION_NO_PLACE, S1_POOL } from './fixtures/s1-place.fixture.ts';

const servePool = async (page: Page) => {
  await page.route(/\/pool\.json/, route => route.fulfill({
    contentType: 'application/json',
    body: JSON.stringify(S1_POOL),
  }));
};

const answer = async (page: Page, text: string) => {
  await page.getByTestId('free-text').fill(text);
  await page.getByTestId('find-roles').click();
  await expect(page.getByTestId('direction-sentence')).toBeVisible();
};

const saveAbout = async (page: Page, cities: string, rights: string) => {
  await page.getByTestId('about-me-trigger').click();
  await expect(page.getByTestId('about-me-dialog')).toBeVisible();
  await page.getByTestId('about-cities').fill(cities);
  await page.getByTestId('about-work-rights').fill(rights);
  await page.getByTestId('about-show-results').click();
  await expect(page.getByTestId('about-me-dialog')).toHaveCount(0);
};

const firstFive = async (page: Page) =>
  page.getByTestId('best-roles').locator('article').evaluateAll(cards =>
    cards.slice(0, 5).map(card => ({
      id: card.getAttribute('data-move-id') ?? '',
      kind: card.getAttribute('data-move-kind') ?? '',
      text: card.textContent ?? '',
      posted: card.querySelector('[data-testid="move-posted"]')?.textContent ?? '',
      checked: card.querySelector('[data-testid="move-checked"]')?.textContent ?? '',
    })),
  );

const reachableText = (text: string): boolean =>
  /Stockholm|Gothenburg|Sweden|Berlin|Germany|\bEU\b|Remote, Sweden/i.test(text);

test('S1: Stockholm engineer with EU work rights sees reachable moves first and posted plus checked dates', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION);
  await saveAbout(page, 'Stockholm', 'EU');
  const cards = await firstFive(page);
  expect(cards.length).toBe(5);
  expect(cards.filter(c => reachableText(c.text)).length).toBeGreaterThanOrEqual(3);
  expect(cards[0]?.text ?? '').not.toMatch(/Remote, US|Austin|New York/);
  expect(cards[0]?.id.startsWith('us-')).toBe(false);
  for (const card of cards) {
    expect(card.posted).toMatch(/^Posted: /);
    expect(card.checked).toMatch(/^checked /);
  }
  await expect(page.getByTestId('best-roles')).not.toContainText(/score|points|Scoring/i);
  await page.getByTestId('view-listing').click();
  await expect(page.locator('[data-move-id="unknown-posted"] [data-testid="move-posted"]')).toHaveText('Posted: Unknown');
  await expect(page.locator('[data-move-id="unknown-posted"] [data-testid="move-checked"]')).toContainText('checked');
});

test('changing place in About me re-ranks the moves list', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION_NO_PLACE);
  await saveAbout(page, 'Stockholm', 'EU');
  const stockholmFirst = await page.getByTestId('best-roles').locator('article[data-move-kind="listing"]').first().getAttribute('data-move-id');
  expect(stockholmFirst === 'se-sthlm' || stockholmFirst === 'se-gbg' || stockholmFirst === 'remote-se' || stockholmFirst === 'unknown-posted').toBe(true);
  await saveAbout(page, 'New York', 'US');
  const usFirst = await page.getByTestId('best-roles').locator('article[data-move-kind="listing"]').first().getAttribute('data-move-id');
  expect(usFirst === 'us-remote' || usFirst === 'us-austin').toBe(true);
  expect(usFirst).not.toBe(stockholmFirst);
});

test('remote-from-Sweden stays reachable and is not region-filtered away', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION);
  await saveAbout(page, 'Stockholm', 'EU');
  await page.getByTestId('view-listing').click();
  await expect(page.locator('[data-move-id="remote-se"]')).toBeVisible();
  const listingIds = await page.getByTestId('best-roles').locator('article[data-move-kind="listing"]').evaluateAll(cards =>
    cards.map(card => card.getAttribute('data-move-id')),
  );
  expect(listingIds.indexOf('remote-se')).toBeGreaterThanOrEqual(0);
  const usRemote = listingIds.indexOf('us-remote');
  if (usRemote >= 0) expect(listingIds.indexOf('remote-se')).toBeLessThan(usRemote);
});
