import { expect, test } from '@playwright/test';
import { sectionBorrow, sectionHarness, sectionShare, summary, workParts } from '../src/compare-copy.ts';

test('the home page links to /compare and the comparison renders', async ({ page }) => {
  await page.goto('/');
  const links = page.getByRole('link', { name: 'Compare with career-ops' });
  await expect(links).toHaveCount(2);
  await expect(links.nth(0)).toHaveAttribute('href', '/compare');
  await expect(links.nth(1)).toHaveAttribute('href', '/compare');
  await links.first().click();
  await expect(page).toHaveURL(/\/compare$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Compare with career-ops' })).toBeVisible();
  await expect(page.getByRole('heading', { level: 2, name: sectionBorrow })).toBeVisible();
  await expect(page.getByRole('heading', { level: 2, name: sectionShare })).toBeVisible();
  await expect(page.getByRole('heading', { level: 2, name: sectionHarness })).toBeVisible();
  const steps = workParts.flatMap(part => part.steps);
  await expect(page.getByTestId('compare-harness').getByRole('listitem')).toHaveCount(steps.length);
  for (const part of workParts) {
    await expect(page.getByRole('heading', { level: 3, name: part.title })).toBeVisible();
  }
  for (const step of steps) await expect(page.getByText(step.text, { exact: true })).toBeVisible();
  const text = await page.getByTestId('compare-page').innerText();
  const borrowAt = text.indexOf(sectionBorrow);
  const shareAt = text.indexOf(sectionShare);
  const harnessAt = text.indexOf(sectionHarness);
  const summaryAt = text.indexOf(summary[0]);
  expect(borrowAt).toBeGreaterThanOrEqual(0);
  expect(shareAt).toBeGreaterThan(borrowAt);
  expect(harnessAt).toBeGreaterThan(shareAt);
  expect(summaryAt).toBeGreaterThan(harnessAt);
  expect(text.indexOf(summary[1])).toBeGreaterThan(summaryAt);
  expect(text).toContain('The public collab-finder app uses the same rule: approval before any submit.');
  expect(text).toContain('Evidence covers about 4 Sep to 5 Nov 2026.');
  expect(text).not.toMatch(/shellyxz|verification plugin|side node|mac-mini/i);
  expect(text).not.toMatch(/\bhelper\b/i);
  expect(text).not.toMatch(/\bAI\b/);
  expect(text).not.toMatch(/\bdemo\b/i);
  expect(text).not.toMatch(/\bgate\b/i);
  await expect(page.locator('form')).toHaveCount(0);
  await expect(page.getByRole('link', { name: 'career-ops' }).first()).toHaveAttribute('href', 'https://github.com/career-ops-hq/career-ops');
  await expect(page.getByRole('link', { name: 'Visualizer' }).first()).toHaveAttribute('href', 'https://github.com/p10ns11y/visualizer');
});
