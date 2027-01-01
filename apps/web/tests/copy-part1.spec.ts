import { expect, test } from '@playwright/test';

const banned = ['Scoring details', 'Compare with career-ops'] as const;
const viewports = [
  { width: 1440, height: 900 },
  { width: 390, height: 844 },
  { width: 844, height: 390 },
] as const;

const hasTerm = (text: string, term: string) => {
  const escaped = term.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return new RegExp(`\\b${escaped}\\b`, 'i').test(text);
};

for (const viewport of viewports) {
  test(`built / at ${viewport.width}x${viewport.height} omits archived seeker copy`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await page.goto('/');
    await expect(page.getByRole('heading', { name: 'What work have you been doing?' })).toBeVisible();
    const start = await page.locator('body').innerText();
    for (const term of banned) expect(hasTerm(start, term), term).toBe(false);

    await page.getByTestId('free-text').fill('Senior backend engineer, Go and Postgres');
    await page.getByTestId('find-roles').click();
    await expect(page.getByTestId('results')).toBeVisible();
    await page.getByTestId('role-open').first().click();
    await expect(page.getByTestId('role-detail')).toBeVisible();
    const opened = await page.locator('body').innerText();
    for (const term of banned) expect(hasTerm(opened, term), term).toBe(false);
  });
}

test('/compare no longer renders the compare page', async ({ page }) => {
  await page.goto('/compare');
  await expect(page.getByTestId('compare-page')).toHaveCount(0);
  await expect(page.getByText('Compare with career-ops')).toHaveCount(0);
});

test('/?all no longer opens the older form', async ({ page }) => {
  await page.goto('/?all');
  await expect(page.getByRole('heading', { name: 'What work have you been doing?' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Find roles' })).toHaveCount(0);
});
