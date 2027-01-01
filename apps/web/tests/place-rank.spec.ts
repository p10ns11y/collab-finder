import { expect, test, type Page } from '@playwright/test';
import { S1_DESCRIPTION, S1_DESCRIPTION_NO_PLACE, S1_POOL, STOCKHOLM_ONLY_POOL } from './fixtures/s1-place.fixture.ts';

const servePool = async (page: Page, pool: unknown = S1_POOL) => {
  await page.route(/\/pool\.json/, route => route.fulfill({
    contentType: 'application/json',
    body: JSON.stringify(pool),
  }));
};

const CODE_RE = /\b(?:SE|EU|UK|US|CA|LATAM|APAC|MEA)\b/;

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
    expect(card.posted).toMatch(/^Posted:\s/);
    expect(card.checked).toMatch(/^checked /);
  }
  await expect(page.getByTestId('best-roles')).not.toContainText(/score|points|Scoring/i);
  await page.getByTestId('view-listing').click();
  await expect(page.locator('[data-move-id="unknown-posted"] [data-testid="move-posted"]')).toHaveText('Posted: Unknown.');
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

test('place re-rank keeps focus on the changed control and announces once', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION_NO_PLACE);
  await saveAbout(page, 'Stockholm', 'European Union');
  await expect(page.getByTestId('about-me-trigger')).toBeFocused();
  await expect(page.getByTestId('rank-status')).toHaveText('Moves updated for Stockholm.');
  await expect(page.locator('[data-testid="rank-status"]')).toHaveCount(1);
});

test('opened move and approved pack survive a place re-rank', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION);
  await saveAbout(page, 'Stockholm', 'European Union');
  const first = page.getByTestId('best-roles').locator('article[data-move-kind="listing"]').first();
  const moveId = await first.getAttribute('data-move-id');
  expect(moveId).toBeTruthy();
  await first.getByTestId('role-open').click();
  await expect(page.locator(`[data-move-id="${moveId}"]`).getByTestId('role-detail')).toBeVisible();
  await page.getByTestId('prepare-pack').click();
  await expect(page.getByTestId('direction-pack')).toBeVisible();
  await page.getByTestId('review-pack').click();
  await page.getByTestId('approve-confirm').click();
  await expect(page.getByTestId('handoff-box')).toBeVisible();
  await saveAbout(page, 'New York', 'United States');
  await expect(page.locator(`[data-move-id="${moveId}"]`).getByTestId('role-detail')).toBeVisible();
  await expect(page.getByTestId('handoff-box')).toBeVisible();
});

test('outside-place count toggles hidden jobs and stays absent at zero', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION_NO_PLACE);
  await saveAbout(page, 'Stockholm', 'European Union');
  const toggle = page.getByTestId('outside-place-toggle');
  await expect(toggle).toBeVisible();
  await expect(toggle).toHaveText(/\d+ more outside Stockholm/);
  await expect(page.locator('[data-move-id="us-austin"]')).toHaveCount(0);
  await expect(toggle).toHaveClass(/umber-rule/);
  await toggle.click();
  await expect(page.getByTestId('outside-place-list').locator('[data-move-id="us-austin"]')).toBeVisible();
  await expect(page.locator('[data-move-id="us-austin"]')).toHaveAttribute('data-outside-place', 'true');
  await expect(page.locator('[data-move-id="us-austin"]')).toHaveClass(/umber-rule/);
});

test('one press on the outside-place count reveals the hidden jobs', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION_NO_PLACE);
  await saveAbout(page, 'Stockholm', 'European Union');
  await expect(page.locator('[data-move-id="us-austin"]')).toHaveCount(0);
  await page.getByTestId('outside-place-toggle').click();
  await expect(page.getByTestId('outside-place-list')).toBeVisible();
  await expect(page.getByTestId('outside-place-list').locator('article').first()).toBeVisible();
  await expect(page.locator('[data-move-id="us-austin"]')).toBeVisible();
});

test('opened move that leaves the place stays pinned until it is closed', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION_NO_PLACE);
  await page.getByTestId('view-listing').click();
  if (await page.getByTestId('show-more').count()) await page.getByTestId('show-more').click();
  const london = page.locator('[data-move-id="uk-onsite"]');
  await expect(london).toBeVisible();
  await london.getByTestId('role-open').click();
  await page.getByTestId('prepare-pack').click();
  await expect(page.getByTestId('direction-pack')).toBeVisible();
  await page.getByTestId('review-pack').click();
  await page.getByTestId('approve-confirm').click();
  await expect(page.getByTestId('handoff-box')).toBeVisible();
  await saveAbout(page, 'Stockholm', 'European Union');
  await expect(london).toBeVisible();
  await expect(london).toHaveClass(/umber-rule/);
  await expect(london.getByTestId('outside-place-note')).toHaveText('Outside Stockholm.');
  await expect(london.getByTestId('role-detail')).toBeVisible();
  await expect(page.getByTestId('handoff-box')).toBeVisible();
  await london.getByTestId('role-open').click();
  await expect(page.locator('[data-testid="best-roles"] [data-move-id="uk-onsite"]')).toHaveCount(0);
});

test('inline place edit leaves cards above the edited control in place', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION_NO_PLACE);
  await page.getByTestId('view-listing').click();
  if (await page.getByTestId('show-more').count()) await page.getByTestId('show-more').click();
  const london = page.locator('[data-move-id="uk-onsite"]');
  await expect(london).toBeVisible();
  const above = page.getByTestId('best-roles').locator('article');
  const londonIndex = await above.evaluateAll(cards => cards.findIndex(card => card.getAttribute('data-move-id') === 'uk-onsite'));
  expect(londonIndex).toBeGreaterThan(0);
  const before = await above.evaluateAll((cards, index) => cards.slice(0, index).map(card => {
    const box = card.getBoundingClientRect();
    return { id: card.getAttribute('data-move-id'), top: box.top + window.scrollY, left: box.left + window.scrollX, width: box.width, height: box.height };
  }), londonIndex);
  await london.getByTestId('role-open').click();
  await page.getByTestId('context-input-place').fill('London');
  await page.getByTestId('context-save-place').click();
  await expect(page.getByTestId('rank-status')).toHaveText('Moves updated for London.');
  const after = await above.evaluateAll((cards, index) => cards.slice(0, index).map(card => {
    const box = card.getBoundingClientRect();
    return { id: card.getAttribute('data-move-id'), top: box.top + window.scrollY, left: box.left + window.scrollX, width: box.width, height: box.height };
  }), londonIndex);
  expect(after).toEqual(before);
});

test('a place or work-right change announces once even when the move ids stay the same', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION_NO_PLACE);
  await saveAbout(page, 'Stockholm', 'Sweden');
  await expect(page.getByTestId('rank-status')).toHaveText('Moves updated for Stockholm.');
  const before = await page.getByTestId('best-roles').locator('article').evaluateAll(cards => cards.map(card => card.getAttribute('data-move-id')));
  await page.evaluate(() => {
    const node = document.querySelector('[data-testid="rank-status"]');
    const seen: string[] = [];
    (window as unknown as { rankNotes: string[] }).rankNotes = seen;
    if (!node) return;
    new MutationObserver(() => { if (node.textContent) seen.push(node.textContent); }).observe(node, { childList: true, characterData: true, subtree: true });
  });
  await saveAbout(page, 'Stockholm', 'European Union');
  await expect(page.getByTestId('rank-status')).toHaveText('Moves updated for Stockholm.');
  const after = await page.getByTestId('best-roles').locator('article').evaluateAll(cards => cards.map(card => card.getAttribute('data-move-id')));
  const notes = await page.evaluate(() => (window as unknown as { rankNotes: string[] }).rankNotes);
  expect(notes.filter(note => note === 'Moves updated for Stockholm.')).toHaveLength(1);
  await expect(page.getByTestId('dwell-status')).not.toHaveAttribute('aria-live', 'polite');
  if (after.join('|') === before.join('|')) expect(after).toEqual(before);
  await saveAbout(page, 'New York', 'United States');
  await expect(page.getByTestId('rank-status')).toHaveText('Moves updated for New York.');
});

test('closing a pinned job moves focus to the outside-place disclosure or the next job', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION_NO_PLACE);
  await page.getByTestId('view-listing').click();
  if (await page.getByTestId('show-more').count()) await page.getByTestId('show-more').click();
  const london = page.locator('[data-move-id="uk-onsite"]');
  await london.getByTestId('role-open').click();
  await saveAbout(page, 'Stockholm', 'European Union');
  await expect(london).toBeVisible();
  await london.getByTestId('role-open').click();
  await expect(london).toHaveCount(0);
  const focused = await page.evaluate(() => document.activeElement?.getAttribute('data-testid') ?? document.activeElement?.tagName ?? '');
  expect(focused).not.toBe('BODY');
  const toggle = page.getByTestId('outside-place-toggle');
  if (await toggle.count()) await expect(toggle).toBeFocused();
  else await expect(page.locator('[data-testid="role-open"]').first()).toBeFocused();
});

test('a reopened job still shows the pack approved earlier in this session', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION);
  await saveAbout(page, 'Stockholm', 'European Union');
  const first = page.getByTestId('best-roles').locator('article[data-move-kind="listing"]').first();
  const moveId = await first.getAttribute('data-move-id');
  expect(moveId).toBeTruthy();
  await first.getByTestId('role-open').click();
  await page.getByTestId('prepare-pack').click();
  await page.getByTestId('review-pack').click();
  await page.getByTestId('approve-confirm').click();
  await expect(page.getByTestId('handoff-box')).toBeVisible();
  await first.getByTestId('role-open').click();
  await expect(page.getByTestId('handoff-box')).toHaveCount(0);
  await page.locator(`[data-move-id="${moveId}"]`).getByTestId('role-open').click();
  await expect(page.getByTestId('handoff-box')).toBeVisible();
  const stored = await page.evaluate(() => sessionStorage.getItem('kanithanj.journey') ?? '');
  expect(stored).toContain(moveId ?? '');
});

test.describe('approved pack reload', () => {
  test.use({ serviceWorkers: 'block' });

const approveOpenPack = async (page: Page) => {
  await page.getByTestId('prepare-pack').click();
  await page.getByTestId('review-pack').click();
  await page.getByTestId('approve-confirm').click();
  await expect(page.getByTestId('handoff-box')).toBeVisible();
};

test('an edited approval restores the exact edited text after reload and reopen', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION);
  await saveAbout(page, 'Stockholm', 'European Union');
  const first = page.getByTestId('best-roles').locator('article[data-move-kind="listing"]').first();
  const moveId = await first.getAttribute('data-move-id');
  expect(moveId).toBeTruthy();
  await first.getByTestId('role-open').click();
  await page.getByTestId('prepare-pack').click();
  const field = page.locator('[data-testid="pack-field-cv-emphasis"] textarea');
  await field.fill('Edited emphasis the person approved.');
  await page.getByTestId('review-pack').click();
  await page.getByTestId('approve-confirm').click();
  await expect(page.getByTestId('handoff-box')).toBeVisible();
  await expect(field).toHaveValue('Edited emphasis the person approved.');
  await page.reload();
  await expect(page.getByTestId('direction-sentence')).toBeVisible();
  await expect(page.locator(`[data-move-id="${moveId}"]`).getByTestId('role-detail')).toBeVisible();
  await expect(page.locator('[data-testid="pack-field-cv-emphasis"] textarea')).toHaveValue('Edited emphasis the person approved.');
  await expect(page.getByTestId('handoff-box')).toBeVisible();
  await page.locator(`[data-move-id="${moveId}"]`).getByTestId('role-open').click();
  await page.locator(`[data-move-id="${moveId}"]`).getByTestId('role-open').click();
  await expect(page.locator('[data-testid="pack-field-cv-emphasis"] textarea')).toHaveValue('Edited emphasis the person approved.');
  await expect(page.getByTestId('handoff-box')).toBeVisible();
});

test('a stored pack that does not match the approved text drops the approval', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION);
  await saveAbout(page, 'Stockholm', 'European Union');
  const first = page.getByTestId('best-roles').locator('article[data-move-kind="listing"]').first();
  const moveId = await first.getAttribute('data-move-id');
  await first.getByTestId('role-open').click();
  await approveOpenPack(page);
  await page.addInitScript(() => {
    const raw = sessionStorage.getItem('kanithanj.journey');
    if (!raw) return;
    const journey = JSON.parse(raw) as { packs?: Record<string, { fields?: Array<{ text: string }> }> };
    const pack = journey.packs ? Object.values(journey.packs)[0] : undefined;
    if (!pack?.fields?.[0]) return;
    pack.fields[0].text = 'text they never approved';
    sessionStorage.setItem('kanithanj.journey', JSON.stringify(journey));
  });
  await page.reload();
  await expect(page.getByTestId('direction-sentence')).toBeVisible();
  const card = page.locator(`[data-move-id="${moveId}"]`);
  if (await card.getByTestId('role-detail').count() === 0) await card.getByTestId('role-open').click();
  await expect(page.getByTestId('handoff-box')).toHaveCount(0);
  await expect(page.getByText('text they never approved')).toHaveCount(0);
});

test('an unedited approval still restores after reload', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION);
  await saveAbout(page, 'Stockholm', 'European Union');
  const first = page.getByTestId('best-roles').locator('article[data-move-kind="listing"]').first();
  const moveId = await first.getAttribute('data-move-id');
  await first.getByTestId('role-open').click();
  await approveOpenPack(page);
  const original = await page.locator('[data-testid="pack-field-cv-emphasis"] textarea').inputValue();
  await page.reload();
  await expect(page.locator(`[data-move-id="${moveId}"]`).getByTestId('role-detail')).toBeVisible();
  await expect(page.locator('[data-testid="pack-field-cv-emphasis"] textarea')).toHaveValue(original);
  await expect(page.getByTestId('handoff-box')).toBeVisible();
});
});

test('outside-place count stays absent when every job is in the chosen place', async ({ page }) => {
  await servePool(page, STOCKHOLM_ONLY_POOL);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION_NO_PLACE);
  await saveAbout(page, 'Stockholm', 'Sweden');
  await expect(page.getByTestId('outside-place-toggle')).toHaveCount(0);
});

test('place and work-rights prompts fit one line at 390px and use plain country names', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION_NO_PLACE);
  await page.getByTestId('view-listing').click();
  if (await page.getByTestId('show-more').count()) await page.getByTestId('show-more').click();
  const onsite = page.locator('[data-move-id="uk-onsite"]');
  await expect(onsite).toBeVisible();
  await onsite.getByTestId('role-open').click();
  const prompt = page.getByTestId('context-prompt-text-place');
  await expect(prompt).toBeVisible();
  const box = await prompt.evaluate(node => {
    const style = getComputedStyle(node);
    const line = Number.parseFloat(style.lineHeight) || Number.parseFloat(style.fontSize) * 1.2;
    return { height: node.getBoundingClientRect().height, line, width: node.scrollWidth, client: node.clientWidth };
  });
  expect(box.height).toBeLessThanOrEqual(box.line + 2);
  expect(box.width).toBeLessThanOrEqual(box.client + 1);
  await expect(page.getByTestId('context-prompt-place')).not.toContainText(CODE_RE);
  await onsite.getByTestId('role-open').click();
  const hybrid = page.locator('[data-move-id="uk-london"]');
  await hybrid.getByTestId('role-open').click();
  const workRights = page.getByTestId('context-prompt-text-workRights');
  await expect(workRights).toHaveText('Where are you allowed to work?');
  const workBox = await workRights.evaluate(node => {
    const style = getComputedStyle(node);
    const line = Number.parseFloat(style.lineHeight) || Number.parseFloat(style.fontSize) * 1.2;
    return { height: node.getBoundingClientRect().height, line, width: node.scrollWidth, client: node.clientWidth };
  });
  expect(workBox.height).toBeLessThanOrEqual(workBox.line + 2);
  expect(workBox.width).toBeLessThanOrEqual(workBox.client + 1);
  await expect(page.getByTestId('context-prompt-workRights')).not.toContainText(CODE_RE);
  await page.getByTestId('about-me-trigger').click();
  await expect(page.getByTestId('about-work-rights')).toHaveAttribute('placeholder', 'e.g. Sweden, Germany');
  const visible = await page.locator('body').innerText();
  expect(visible).not.toMatch(CODE_RE);
});

test('remote job with unknown region stays listed and shows the unknown line', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION);
  await saveAbout(page, 'Stockholm', 'European Union');
  await page.getByTestId('view-listing').click();
  if (await page.getByTestId('show-more').count()) await page.getByTestId('show-more').click();
  const unknown = page.locator('[data-move-id="remote-unknown"]');
  await expect(unknown).toBeVisible();
  const listingIds = await page.getByTestId('best-roles').locator('article[data-move-kind="listing"]').evaluateAll(cards =>
    cards.map(card => card.getAttribute('data-move-id')),
  );
  expect(listingIds.indexOf('remote-se')).toBeGreaterThanOrEqual(0);
  expect(listingIds.indexOf('remote-unknown')).toBeGreaterThan(listingIds.indexOf('remote-se'));
  await unknown.getByTestId('role-open').click();
  const line = unknown.getByTestId('remote-region-unknown');
  await expect(line).toHaveText('Where you can work from: Unknown.');
  await expect(line).toHaveClass(/umber-rule/);
  const colors = await line.evaluate(node => {
    const style = getComputedStyle(node);
    return { bg: style.backgroundColor, border: style.borderLeftColor };
  });
  expect(colors.bg).not.toMatch(/255,\s*255,\s*0|255,\s*2[0-4]\d,\s*0/);
});

const daysAgoIso = (days: number): string => {
  const d = new Date();
  d.setUTCDate(d.getUTCDate() - days);
  return d.toISOString().slice(0, 10);
};

const foldRow = (
  id: string,
  company: string,
  title: string,
  posted: string | null,
) => ({
  id,
  source: 'greenhouse',
  company,
  title,
  url: `https://jobs.example.com/${id}`,
  location: 'Stockholm, Sweden',
  remote: 'hybrid' as const,
  region: 'SE',
  role_tags: ['software'],
  seniority: 'senior',
  posted_at: posted,
  status: 'open' as const,
  status_checked_at: new Date().toISOString(),
});

const FOLD_POOL = {
  version: 'fold-posted-fixture',
  checkedRange: { from: new Date().toISOString(), to: new Date().toISOString() },
  rows: [
    foldRow('fresh-row', 'North Works', 'Senior Software Engineer', daysAgoIso(2)),
    foldRow('fde-12', 'South Works', 'Forward Deployed Software Engineer', daysAgoIso(12)),
    foldRow('old-90', 'East Works', 'Senior Software Engineer, Platform', daysAgoIso(90)),
    foldRow('unknown-date', 'West Works', 'Senior Software Engineer, Tools', null),
  ],
};

const postedTextOf = (iso: string): string => {
  const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
  const d = new Date(Date.parse(iso));
  return `${d.getUTCDate()} ${months[d.getUTCMonth()]} ${d.getUTCFullYear()}`;
};

test('umber class appears only on demoted rows and rows with unknown dates', async ({ page }) => {
  await servePool(page, FOLD_POOL);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION);
  await saveAbout(page, 'Stockholm', 'European Union');
  await page.getByTestId('view-listing').click();
  if (await page.getByTestId('show-more').count()) await page.getByTestId('show-more').click();
  const posted = (id: string) => page.locator(`[data-move-id="${id}"] [data-testid="move-posted"]`);
  await expect(posted('fde-12')).toHaveClass(/umber-rule/);
  await expect(posted('unknown-date')).toHaveClass(/umber-rule/);
  await expect(posted('fresh-row')).not.toHaveClass(/umber-rule/);
  await expect(posted('old-90')).toHaveClass(/umber-rule/);
  await expect(posted('unknown-date')).toHaveText('Posted: Unknown.');
  await expect(page.locator('[data-move-id="unknown-date"] [data-testid="likely-stale"]')).toHaveCount(0);
  const unknownColors = await posted('unknown-date').evaluate(node => getComputedStyle(node).backgroundColor);
  expect(unknownColors).not.toMatch(/255,\s*255,\s*0|255,\s*2[0-4]\d,\s*0/);
  await expect(posted('fde-12')).toHaveCSS('font-variant-numeric', 'tabular-nums');
});

test('a 90-day row ranks below a 12-day FDE row in the moves list', async ({ page }) => {
  await servePool(page, FOLD_POOL);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION);
  await saveAbout(page, 'Stockholm', 'European Union');
  await page.getByTestId('view-listing').click();
  if (await page.getByTestId('show-more').count()) await page.getByTestId('show-more').click();
  const listingIds = await page.getByTestId('best-roles').locator('article[data-move-kind="listing"]').evaluateAll(cards =>
    cards.map(card => card.getAttribute('data-move-id')),
  );
  expect(listingIds.indexOf('fde-12')).toBeGreaterThanOrEqual(0);
  expect(listingIds.indexOf('old-90')).toBeGreaterThan(listingIds.indexOf('fde-12'));
});

test('the posted line text matches the demoted date and age format', async ({ page }) => {
  await servePool(page, FOLD_POOL);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION);
  await saveAbout(page, 'Stockholm', 'European Union');
  await page.getByTestId('view-listing').click();
  if (await page.getByTestId('show-more').count()) await page.getByTestId('show-more').click();
  const postedAt = FOLD_POOL.rows[1]!.posted_at!;
  const age = Math.max(0, Math.floor((Date.now() - Date.parse(postedAt)) / 86_400_000));
  const ageText = age === 1 ? '1 day ago.' : `${age} days ago.`;
  await expect(page.locator('[data-move-id="fde-12"] [data-testid="move-posted"]')).toHaveText(
    `Posted: ${postedTextOf(postedAt)}, ${ageText}`,
  );
  const freshAt = FOLD_POOL.rows[0]!.posted_at!;
  const freshAge = Math.max(0, Math.floor((Date.now() - Date.parse(freshAt)) / 86_400_000));
  const freshAgeText = freshAge === 1 ? '1 day ago.' : `${freshAge} days ago.`;
  await expect(page.locator('[data-move-id="fresh-row"] [data-testid="move-posted"]')).toHaveText(
    `Posted: ${postedTextOf(freshAt)}, ${freshAgeText}`,
  );
  await expect(page.locator('[data-move-id="fresh-row"] [data-testid="move-posted"]')).not.toHaveClass(/umber-rule/);
});

test('a 90-day or older row gets the umber class', async ({ page }) => {
  await servePool(page, FOLD_POOL);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION);
  await saveAbout(page, 'Stockholm', 'European Union');
  await page.getByTestId('view-listing').click();
  if (await page.getByTestId('show-more').count()) await page.getByTestId('show-more').click();
  await expect(page.locator('[data-move-id="old-90"] [data-testid="move-posted"]')).toHaveClass(/umber-rule/);
});

const postedLineBoxes = async (page: Page, id: string) =>
  page.locator(`[data-move-id="${id}"] [data-testid="move-posted"]`).evaluate(node => {
    const text = node.textContent ?? '';
    const textNode = node.firstChild;
    if (!textNode || textNode.nodeType !== Node.TEXT_NODE) return { text, lines: [text] };
    const range = document.createRange();
    const lines: string[] = [];
    let current = '';
    let lastTop: number | null = null;
    for (let i = 0; i < text.length; i += 1) {
      range.setStart(textNode, i);
      range.setEnd(textNode, i + 1);
      const top = range.getBoundingClientRect().top;
      if (lastTop !== null && Math.abs(top - lastTop) > 2) {
        lines.push(current);
        current = '';
      }
      current += text[i] ?? '';
      lastTop = top;
    }
    if (current) lines.push(current);
    return { text, lines };
  });

test('at 280 px and 320 px the posted line breaks only after the comma', async ({ page }) => {
  await servePool(page, FOLD_POOL);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION);
  await saveAbout(page, 'Stockholm', 'European Union');
  await page.getByTestId('view-listing').click();
  if (await page.getByTestId('show-more').count()) await page.getByTestId('show-more').click();
  for (const width of [280, 320]) {
    await page.setViewportSize({ width, height: 720 });
    const box = await postedLineBoxes(page, 'fde-12');
    expect(box.text).toContain('\u00a0');
    expect(box.lines.some(line => line.trim() === 'ago' || line.trim() === 'ago.')).toBe(false);
    expect(box.lines.length).toBe(2);
    expect(box.lines[0]?.trimEnd().endsWith(',')).toBe(true);
    expect(box.lines[1]?.replaceAll('\u00a0', ' ').trim()).toMatch(/^\d+ days? ago\.$/);
    const date = box.text.split(', ')[0] ?? '';
    expect(date.includes(' ')).toBe(false);
  }
});
