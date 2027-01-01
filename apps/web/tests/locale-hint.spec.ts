import { expect, test, type Page } from '@playwright/test';
import { S1_DESCRIPTION, S1_DESCRIPTION_NO_PLACE, S1_POOL } from './fixtures/s1-place.fixture.ts';

const AUSTIN = 'Senior software engineer, TypeScript and Rust, nine years building product systems. Austin.';
const LONDON = 'Senior software engineer, TypeScript and Rust, nine years building product systems. London.';
const CODE_RE = /\b(?:SE|EU|UK|US|CA|LATAM|APAC|MEA)\b/;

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

const addPaste = async (page: Page, kindLabel: string, text: string) => {
  const input = page.getByTestId('paste-move-input');
  if (!(await input.isVisible())) {
    await page.getByText('Paste a link or add your own move (optional)').click();
  }
  await expect(input).toBeVisible();
  await page.locator('select').selectOption({ label: kindLabel });
  await input.fill(text);
  await page.getByTestId('add-pasted-move').click();
};

const moveIds = async (page: Page) =>
  page.getByTestId('best-roles').locator('article').evaluateAll(cards =>
    cards.map(card => card.getAttribute('data-move-id') ?? ''),
  );

const openFirst = async (page: Page) => {
  await page.getByTestId('best-roles').getByTestId('role-open').first().click();
  await expect(page.getByTestId('role-detail')).toBeVisible();
};

const openKind = async (page: Page, kind: string) => {
  const opened = page.locator('[data-testid="role-open"][aria-expanded="true"]');
  if (await opened.count()) await opened.click();
  await page.locator(`[data-move-kind="${kind}"]`).getByTestId('role-open').first().click();
  await expect(page.getByTestId('role-detail')).toBeVisible();
};

test('A1: Stockholm job shows the Sweden hint and keeps the no-locale move order', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION);
  const before = await moveIds(page);
  expect(before.length).toBeGreaterThan(0);
  await openFirst(page);
  await expect(page.getByTestId('locale-hint-line')).toHaveText('Contact the team directly if no ad fits.');
  await expect(page.getByTestId('locale-hint')).toHaveCount(1);
  expect(await moveIds(page)).toEqual(before);
  await expect(page.getByTestId('rank-status')).toHaveCount(1);
  await expect(page.locator('[aria-live]')).toHaveCount(1);
});

test('A2: Austin job shows the US hint', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, AUSTIN);
  await openFirst(page);
  await expect(page.getByTestId('locale-hint-line')).toHaveText("Apply on the company's own careers page.");
});

test('A3: no place or London shows the neutral line and the country question with no codes', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION_NO_PLACE);
  await openFirst(page);
  await expect(page.getByTestId('locale-hint-line')).toHaveText('Ask one person who does this work how they got in.');
  await expect(page.getByTestId('locale-hint')).toContainText('Which country are you looking in?');
  await expect(page.getByTestId('hint-country')).toHaveValue('');
  await expect(page.getByTestId('hint-country').locator('option', { hasText: 'Sweden' })).toHaveCount(1);
  await expect(page.getByTestId('hint-country').locator('option', { hasText: 'United States' })).toHaveCount(1);
  expect(await page.getByTestId('locale-hint').innerText()).not.toMatch(CODE_RE);
  const before = await moveIds(page);
  await page.getByTestId('hint-country').selectOption('SE');
  await expect(page.getByTestId('locale-hint-line')).toHaveText('Contact the team directly if no ad fits.');
  await expect(page.getByTestId('hint-country')).toHaveValue('SE');
  expect(await moveIds(page)).toEqual(before);

  await page.goto('/');
  await answer(page, LONDON);
  await openFirst(page);
  await expect(page.getByTestId('locale-hint-line')).toHaveText('Ask one person who does this work how they got in.');
  await expect(page.getByTestId('locale-hint')).toContainText('Which country are you looking in?');
  expect(await page.getByTestId('locale-hint').innerText()).not.toMatch(CODE_RE);
});

test('A4: rendered hints stay measured and hypothesis lines never show', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await addPaste(page, 'Study paths', 'Field study notes');
  await addPaste(page, 'Projects', 'Small systems project');
  await addPaste(page, 'People', 'Former teammate');
  await answer(page, S1_DESCRIPTION);
  await openFirst(page);
  await expect(page.getByTestId('locale-hint-line')).toHaveText('Contact the team directly if no ad fits.');
  await expect(page.locator('body')).not.toContainText('Go to a meetup in your field this month.');
  await page.getByTestId('view-skill').click();
  await openKind(page, 'skill');
  await expect(page.getByTestId('locale-hint-line')).toHaveText('Mention this skill in your personal letter.');
  await page.getByTestId('view-study').click();
  await openKind(page, 'study');
  await expect(page.getByTestId('locale-hint')).toHaveCount(0);
  await expect(page.locator('body')).not.toContainText("Check Arbetsförmedlingen's guidance for this field.");
  await page.getByTestId('view-project').click();
  await openKind(page, 'project');
  await expect(page.getByTestId('locale-hint-line')).toHaveText('Show this work when you contact a team directly.');
  await page.getByTestId('view-person').click();
  await openKind(page, 'person');
  await expect(page.getByTestId('locale-hint-line')).toHaveText('Ask someone you worked with for an introduction.');

  await page.goto('/');
  await addPaste(page, 'Study paths', 'Field study notes');
  await addPaste(page, 'Projects', 'Small systems project');
  await addPaste(page, 'People', 'Former teammate');
  await answer(page, AUSTIN);
  await openFirst(page);
  await expect(page.getByTestId('locale-hint-line')).toHaveText("Apply on the company's own careers page.");
  await expect(page.locator('body')).not.toContainText('Post what you built and link it in your application.');
  await page.getByTestId('view-project').click();
  await openKind(page, 'project');
  await expect(page.getByTestId('locale-hint')).toHaveCount(0);
  await page.getByTestId('view-study').click();
  await openKind(page, 'study');
  await expect(page.getByTestId('locale-hint')).toHaveCount(0);
  await page.getByTestId('view-person').click();
  await openKind(page, 'person');
  await expect(page.getByTestId('locale-hint-line')).toHaveText('Ask for a referral before you apply.');
});

test('A5: hint copy has no trait lines, codes, or developer text', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION_NO_PLACE);
  await openFirst(page);
  const text = await page.getByTestId('locale-hint').innerText();
  expect(text).not.toMatch(CODE_RE);
  expect(text).not.toMatch(/%|in Sweden people|TODO|FIXME|lorem|undefined|null/i);
  expect(text).toContain('Ask one person who does this work how they got in.');
  expect(text).toContain('Which country are you looking in?');
});

test('A6: a hint sends or submits nothing', async ({ page }) => {
  const writes: string[] = [];
  page.on('request', request => {
    if (request.method() !== 'GET' && request.method() !== 'HEAD') writes.push(`${request.method()} ${request.url()}`);
  });
  await servePool(page);
  await page.goto('/');
  await answer(page, S1_DESCRIPTION_NO_PLACE);
  await openFirst(page);
  writes.length = 0;
  await page.getByTestId('locale-hint-line').click();
  await page.getByTestId('hint-country').selectOption('US');
  await expect(page.getByTestId('locale-hint-line')).toHaveText("Apply on the company's own careers page.");
  await page.getByTestId('locale-hint-line').click();
  expect(writes).toEqual([]);
  await expect(page.getByTestId('locale-hint').locator('form')).toHaveCount(0);
});

for (const width of [280, 320, 390, 1280] as const) {
  test(`opened hint fits at ${width} px and rank-status stays the only live region`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await servePool(page);
    await page.goto('/');
    await answer(page, S1_DESCRIPTION_NO_PLACE);
    await openFirst(page);
    await expect(page.getByTestId('locale-hint-line')).toBeVisible();
    await expect(page.getByTestId('hint-country')).toBeVisible();
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect(overflow).toBeLessThanOrEqual(1);
    await expect(page.getByTestId('rank-status')).toHaveCount(1);
    await expect(page.locator('[aria-live]')).toHaveCount(1);
  });
}

test('hint sits in the metadata stack after the dates and the country control is not inside a button', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, LONDON);
  await openFirst(page);
  const card = page.getByTestId('best-roles').locator('article').first();
  const placement = await card.evaluate(el => {
    const checked = el.querySelector('[data-testid="move-checked"]');
    const hint = el.querySelector('[data-testid="locale-hint"]');
    const reason = el.querySelector('[data-testid="move-reason"]');
    const open = el.querySelector('[data-testid="role-open"]');
    const select = el.querySelector('[data-testid="hint-country"]');
    return {
      hintAfterChecked: Boolean(checked && hint && (checked.compareDocumentPosition(hint) & Node.DOCUMENT_POSITION_FOLLOWING)),
      hintBeforeReason: Boolean(hint && reason && (hint.compareDocumentPosition(reason) & Node.DOCUMENT_POSITION_FOLLOWING)),
      hintInButton: Boolean(open && hint && open.contains(hint)),
      selectInButton: Boolean(select?.closest('button')),
      selectTag: select?.tagName ?? '',
    };
  });
  expect(placement.hintAfterChecked).toBe(true);
  expect(placement.hintBeforeReason).toBe(true);
  expect(placement.hintInButton).toBe(false);
  expect(placement.selectInButton).toBe(false);
  expect(placement.selectTag).toBe('SELECT');
  await page.getByTestId('role-open').first().click();
  await expect(page.getByTestId('locale-hint')).toHaveCount(0);
});

test('choosing a country keeps focus on the select and a reload keeps the country', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, LONDON);
  await openFirst(page);
  const select = page.getByTestId('hint-country');
  await select.focus();
  await select.selectOption('SE');
  await expect(page.getByTestId('locale-hint-line')).toHaveText('Contact the team directly if no ad fits.');
  await expect(select).toBeFocused();
  await expect(select).toHaveValue('SE');
  const stored = await page.evaluate(() => sessionStorage.getItem('kanithanj.journey') ?? '');
  expect(stored).toContain('"hintCountry":"SE"');
  await page.reload();
  await expect(page.getByTestId('direction-sentence')).toBeVisible();
  if (await page.getByTestId('locale-hint-line').count() === 0) await openFirst(page);
  await expect(page.getByTestId('locale-hint-line')).toHaveText('Contact the team directly if no ad fits.');
  await expect(page.getByTestId('hint-country')).toHaveValue('SE');
});

test('with reduced motion, choosing a country keeps focus on the select', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await servePool(page);
  await page.goto('/');
  await answer(page, LONDON);
  await openFirst(page);
  const select = page.getByTestId('hint-country');
  await select.focus();
  await select.selectOption('SE');
  await expect(page.getByTestId('locale-hint-line')).toHaveText('Contact the team directly if no ad fits.');
  await expect(select).toBeFocused();
  await select.selectOption('US');
  await expect(select).toBeFocused();
});

test('the empty country option reads Choose a country and cannot be picked', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, LONDON);
  await openFirst(page);
  const placeholder = page.getByTestId('hint-country').locator('option[value=""]');
  await expect(placeholder).toHaveText('Choose a country');
  expect(await placeholder.evaluate(option => (option as HTMLOptionElement).disabled)).toBe(true);
});

test('changing country announces once and the same value stays quiet', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await answer(page, LONDON);
  await openFirst(page);
  await page.evaluate(() => {
    const node = document.querySelector('[data-testid="rank-status"]');
    const notes: string[] = [];
    (window as unknown as { hintNotes: string[] }).hintNotes = notes;
    if (!node) return;
    new MutationObserver(() => {
      const text = node.textContent ?? '';
      if (text) notes.push(text);
    }).observe(node, { childList: true, characterData: true, subtree: true });
  });
  await page.getByTestId('hint-country').selectOption('SE');
  await expect(page.getByTestId('rank-status')).toHaveText('Sweden. Contact the team directly if no ad fits.');
  await page.getByTestId('hint-country').selectOption('SE');
  await expect(page.getByTestId('rank-status')).toHaveText('Sweden. Contact the team directly if no ad fits.');
  const notes = await page.evaluate(() => (window as unknown as { hintNotes: string[] }).hintNotes);
  expect(notes.filter(note => note === 'Sweden. Contact the team directly if no ad fits.')).toHaveLength(1);
});

test('a move with no shown hint renders no hint block', async ({ page }) => {
  await servePool(page);
  await page.goto('/');
  await addPaste(page, 'Study paths', 'Field study notes');
  await answer(page, AUSTIN);
  await page.getByTestId('view-study').click();
  await openKind(page, 'study');
  await expect(page.getByTestId('locale-hint')).toHaveCount(0);
  await expect(page.getByTestId('locale-hint-checked')).toHaveCount(0);
  await expect(page.getByTestId('role-detail')).toBeVisible();
});
