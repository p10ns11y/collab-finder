import { expect, test } from '../../apps/web/node_modules/@playwright/test/index.mjs';

const DESCRIPTION = 'Senior backend engineer, Go and Postgres, distributed systems';

test('direction-screen journey: describe work, open a listing, prepare, approve, and record a move', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'What work have you been doing?' })).toBeVisible();
  await page.getByTestId('free-text').fill(DESCRIPTION);
  await page.getByTestId('find-roles').click();
  await expect(page.getByTestId('direction-sentence')).toBeVisible();
  await expect(page.getByTestId('next-action')).toBeVisible();

  await page.getByTestId('view-listing').click();
  await page.getByTestId('role-open').first().click();
  await expect(page.getByTestId('reveal')).toHaveAttribute('data-step', 'destinationOpen.listing');
  await page.getByTestId('prepare-pack').click();
  await expect(page.getByTestId('direction-pack')).toBeVisible();

  await page.getByTestId('review-pack').click();
  await expect(page.getByTestId('approve-dialog')).toBeVisible();
  await page.getByTestId('approve-confirm').click();
  await expect(page.getByTestId('handoff-box')).toBeVisible();

  await page.getByTestId('record-person-word').click();
  await expect(page.getByTestId('track-box')).toBeVisible();
  await page.getByTestId('confirm-seen').click();
  await page.getByTestId('outcome-next').click();
  await expect(page.getByTestId('outcome-done')).toBeVisible();
});
