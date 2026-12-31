import { expect, test, type Page, type Request } from '@playwright/test';
import { mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { fixtureCatalogMoves } from './fixtures/direction-catalog.fixture.ts';

const DESCRIPTION = 'Senior backend engineer, Go and Postgres, distributed systems';
const ALL_KINDS = ['listing', 'project', 'collaboration', 'study', 'person', 'skill'] as const;
const UNCONNECTED_KINDS = ['project', 'collaboration', 'person'] as const;

const answerQuestion = async (page: Page, text = DESCRIPTION) => {
  await page.getByTestId('free-text').fill(text);
  await page.getByTestId('find-roles').click();
  await expect(page.getByTestId('direction-sentence')).toBeVisible();
};

test('KD-01, KD-06, KD-15: no overflow, clipping or overlap from 280 to 3840 px and 844x390, with blocking screenshots', async ({ page }) => {
  const shotDir = process.env['KD_SCREENSHOT_DIR'];
  if (shotDir) mkdirSync(shotDir, { recursive: true });
  const widths: ReadonlyArray<[number, number, string]> = [
    [280, 640, '280'],
    [320, 568, '320'],
    [360, 800, '360'],
    [390, 844, '390'],
    [844, 390, '844x390'],
    [1024, 768, '1024'],
    [1280, 800, '1280'],
    [3840, 2160, '3840'],
  ];

  for (const [width, height, label] of widths) {
    await page.setViewportSize({ width, height });
    await page.goto('/');
    await expect(page.getByRole('heading', { name: 'What work have you been doing?' })).toBeVisible();
    const askOverflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect(askOverflow, `ask overflow at ${label}`).toBeLessThanOrEqual(1);
    if (shotDir && ['1280', '1024', '390', '360', '320', '844x390'].includes(label)) {
      await page.screenshot({ path: join(shotDir, `ask-${label}.png`), fullPage: true });
    }

    await answerQuestion(page);
    const resOverflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect(resOverflow, `results overflow at ${label}`).toBeLessThanOrEqual(1);

    const contained = await page.evaluate(vw => {
      const items = [...document.querySelectorAll('[data-testid="reveal"] [data-testid="likely-stale"], [data-testid="reveal"] button, [data-testid="reveal"] article, [data-testid="move-type-views"]')];
      return items.every(el => {
        if (vw < 1024 && el.tagName === 'BUTTON' && el.closest('[data-testid="move-type-views"]')) return true;
        const r = el.getBoundingClientRect();
        return r.width === 0 || (r.left >= -1 && r.right <= vw + 1);
      });
    }, width);
    expect(contained, `containment at ${label}`).toBe(true);

    const chipLayout = await page.evaluate(() => {
      const rail = document.querySelector('[data-testid="move-type-views"]')!;
      const railRect = rail.getBoundingClientRect();
      const style = getComputedStyle(rail);
      const buttons = [...rail.querySelectorAll('button')];
      const tops = buttons.map(el => Math.round(el.getBoundingClientRect().top));
      const allInsideRail = buttons.every(el => {
        const r = el.getBoundingClientRect();
        return r.left >= railRect.left - 1 && r.right <= railRect.right + 1;
      });
      return {
        rows: new Set(tops).size,
        maskImage: style.maskImage || style.webkitMaskImage || 'none',
        overflowX: style.overflowX,
        railOverflow: rail.scrollWidth - rail.clientWidth,
        allInsideRail,
      };
    });
    if (width >= 1024) {
      expect(chipLayout.rows, `move-type chips single row at ${label}`).toBe(1);
      expect(chipLayout.maskImage, `no mask at ${label}`).toBe('none');
      expect(chipLayout.overflowX, `no sideways scroll at ${label}`).toBe('visible');
      expect(chipLayout.railOverflow, `no rail overflow at ${label}`).toBeLessThanOrEqual(1);
      expect(chipLayout.allInsideRail, `all move-type chips including Skills fully visible at ${label}`).toBe(true);
    } else {
      expect(chipLayout.rows, `move-type chips single row at ${label}`).toBe(1);
      expect(chipLayout.maskImage, `edge fade below 1024 at ${label}`).toContain('linear-gradient');
    }

    if (shotDir && ['1280', '1024', '390', '360', '320', '844x390'].includes(label)) {
      await page.screenshot({ path: join(shotDir, `direction-${label}.png`), fullPage: true });
    }
  }
});

test('KD-02: at 200% zoom the direction sentence, first move and action remain reachable with no sideways scroll', async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 400 });
  await page.goto('/');
  await answerQuestion(page);
  await expect(page.getByTestId('direction-sentence')).toBeVisible();
  await expect(page.getByTestId('next-action')).toBeVisible();
  await expect(page.getByTestId('role-open').first()).toBeVisible();
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(overflow).toBeLessThanOrEqual(1);
});

test('KD-03 & KD-04: every button and control stays >= 44 px tall at every width and on coarse pointers, inputs >= 16 px on mobile', async ({ page, browser }) => {
  const minControlHeight = (p: Page, selector = 'a, button, summary, select, input:not([type="checkbox"]):not([type="radio"])') =>
    p.evaluate(sel => {
      const controls = [...document.querySelectorAll(sel)].filter(el => (el as HTMLElement).offsetParent !== null);
      return Math.min(...controls.map(el => el.getBoundingClientRect().height));
    }, selector);

  for (const [width, height] of [[1024, 768], [1280, 800]] as const) {
    await page.setViewportSize({ width, height });
    await page.goto('/');
    expect(await minControlHeight(page), `ask min height at ${width}`).toBeGreaterThanOrEqual(44);
    await answerQuestion(page);
    expect(await minControlHeight(page), `results min height at ${width}`).toBeGreaterThanOrEqual(44);
    if (await page.getByTestId('flagged-toggle').count()) {
      await page.getByTestId('flagged-toggle').click();
      expect(await minControlHeight(page), `flagged open min height at ${width}`).toBeGreaterThanOrEqual(44);
    }
    await page.getByTestId('about-me-trigger').click();
    await expect(page.getByTestId('about-me-dialog')).toBeVisible();
    expect(await minControlHeight(page), `dialog min height at ${width}`).toBeGreaterThanOrEqual(44);
    await page.keyboard.press('Escape');
  }

  for (const [width, height] of [[390, 844], [1024, 768], [1280, 800]] as const) {
    const touchCtx = await browser.newContext({ viewport: { width, height }, hasTouch: true, isMobile: true });
    const touchPage = await touchCtx.newPage();
    await touchPage.goto('/');
    expect(await touchPage.evaluate(() => window.matchMedia('(pointer: coarse)').matches), `coarse pointer at ${width}`).toBe(true);
    const askInputSizes = await touchPage.evaluate(() =>
      [...document.querySelectorAll('textarea, input, select')].filter(el => (el as HTMLElement).offsetParent !== null)
        .map(el => parseFloat(getComputedStyle(el).fontSize)));
    expect(Math.min(...askInputSizes)).toBeGreaterThanOrEqual(16);

    expect(await minControlHeight(touchPage, 'a, button, summary, select, input[type="checkbox"], input[type="radio"]'), `ask coarse min height at ${width}`).toBeGreaterThanOrEqual(44);

    await answerQuestion(touchPage);
    expect(await minControlHeight(touchPage, 'a, button, summary, select, input[type="checkbox"], input[type="radio"]'), `results coarse min height at ${width}`).toBeGreaterThanOrEqual(44);

    if (await touchPage.getByTestId('flagged-toggle').count()) {
      await touchPage.getByTestId('flagged-toggle').click();
      expect(await minControlHeight(touchPage, 'a, button, summary, select, input[type="checkbox"], input[type="radio"]'), `flagged coarse min height at ${width}`).toBeGreaterThanOrEqual(44);
    }

    await touchPage.getByTestId('about-me-trigger').click();
    await expect(touchPage.getByTestId('about-me-dialog')).toBeVisible();
    expect(await minControlHeight(touchPage, 'a, button, summary, select, input[type="checkbox"], input[type="radio"]'), `dialog coarse min height at ${width}`).toBeGreaterThanOrEqual(44);
    const dialogInputSizes = await touchPage.evaluate(() =>
      [...document.querySelectorAll('dialog input[type="text"], dialog input:not([type])')].map(el => parseFloat(getComputedStyle(el).fontSize)));
    expect(Math.min(...dialogInputSizes)).toBeGreaterThanOrEqual(16);
    await touchCtx.close();
  }
});

test('KD-05: stage line, direction sentence, Change link and next action stay in view and do not move across viewports', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  const viewports: ReadonlyArray<[number, number]> = [
    [1280, 800],
    [844, 390],
    [390, 844],
    [360, 800],
    [320, 568],
  ];

  for (const [width, height] of viewports) {
    await page.setViewportSize({ width, height });
    await page.goto('/');
    await answerQuestion(page);

    const coords = async () => page.evaluate(() => {
      const box = (id: string) => {
        const r = document.querySelector(`[data-testid="${id}"]`)!.getBoundingClientRect();
        return { x: Math.round(r.left + window.scrollX), y: Math.round(r.top + window.scrollY), top: Math.round(r.top), bottom: Math.round(r.bottom) };
      };
      return {
        scrollY: Math.round(window.scrollY),
        stage: box('stage-line'),
        sentence: box('direction-sentence'),
        change: box('change-direction'),
        next: box('next-action'),
      };
    });

    const before = await coords();
    expect(before.scrollY, `scrollY after answer at ${width}x${height}`).toBe(0);
    expect(before.stage.top, `stage in view at ${width}x${height}`).toBeGreaterThanOrEqual(0);
    expect(before.sentence.top, `sentence in view at ${width}x${height}`).toBeGreaterThanOrEqual(0);

    await page.getByTestId('role-open').first().evaluate(el => (el as HTMLButtonElement).click());
    await expect(page.getByTestId('role-detail')).toBeVisible();
    const afterOpen = await coords();
    expect(afterOpen.scrollY, `scrollY after open at ${width}x${height}`).toBe(0);
    expect(afterOpen.stage.top, `stage stays in view on open at ${width}x${height}`).toBeGreaterThanOrEqual(0);
    expect(afterOpen.sentence.top, `sentence stays in view on open at ${width}x${height}`).toBeGreaterThanOrEqual(0);
    expect(Math.abs(afterOpen.stage.y - before.stage.y)).toBeLessThanOrEqual(1);
    expect(Math.abs(afterOpen.change.y - before.change.y)).toBeLessThanOrEqual(1);
    expect(Math.abs(afterOpen.next.y - before.next.y)).toBeLessThanOrEqual(1);
    expect(Math.abs(afterOpen.stage.x - before.stage.x)).toBeLessThanOrEqual(1);

    await page.getByTestId('prepare-pack').evaluate(el => (el as HTMLButtonElement).click());
    await expect(page.getByTestId('direction-pack')).toBeVisible();
    const afterPack = await coords();
    expect(afterPack.scrollY, `scrollY after pack at ${width}x${height}`).toBe(0);
    expect(Math.abs(afterPack.stage.y - before.stage.y)).toBeLessThanOrEqual(1);
    expect(Math.abs(afterPack.change.y - before.change.y)).toBeLessThanOrEqual(1);
    expect(Math.abs(afterPack.next.y - before.next.y)).toBeLessThanOrEqual(1);

    await expect(page.getByTestId('stale-warning')).toBeVisible();
    const afterWarning = await coords();
    expect(Math.abs(afterWarning.stage.y - before.stage.y)).toBeLessThanOrEqual(1);
    expect(Math.abs(afterWarning.change.y - before.change.y)).toBeLessThanOrEqual(1);
    expect(Math.abs(afterWarning.next.y - before.next.y)).toBeLessThanOrEqual(1);
  }
});

test('KD-07, KD-08, KD-09: axe clean, no looping animations, instant swaps under reduced motion, no sound', async ({ page }) => {
  const { default: AxeBuilder } = await import('@axe-core/playwright');
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/');
  await answerQuestion(page);

  const axe = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
  expect(axe.violations.map(v => v.id)).toEqual([]);

  const checks = await page.evaluate(() => {
    const audioCount = document.querySelectorAll('audio, video').length;
    const looping = document.getAnimations().filter(a => a.effect?.getComputedTiming().iterations === Infinity).length;
    const animName = getComputedStyle(document.querySelector('[data-testid="direction-sentence"]')!).animationName;
    return { audioCount, looping, animName };
  });
  expect(checks.audioCount).toBe(0);
  expect(checks.looping).toBe(0);
  expect(checks.animName).toBe('none');
});

test('KD-10 & KD-25: active moves show kind 1st, posted date 2nd, checked date beside it, plain reason, and unconnected kinds show No source connected yet', async ({ page }) => {
  await page.goto('/');
  await answerQuestion(page);

  for (const kind of ['listing', 'skill'] as const) {
    await page.getByTestId(`view-${kind}`).click();
    await expect(page.getByTestId('reveal')).toHaveAttribute('data-step', 'results');
    const card = page.getByTestId('best-roles').locator('article').first();
    await expect(card).toBeVisible();
    const order = await card.evaluate(el => {
      const meta = el.querySelector('[data-testid="move-meta"]')!;
      const text = meta.textContent ?? '';
      const kindText = el.querySelector('[data-testid="move-kind"]')?.textContent ?? '';
      const postedText = el.querySelector('[data-testid="move-posted"]')?.textContent ?? '';
      const checkedText = el.querySelector('[data-testid="move-checked"]')?.textContent ?? '';
      const reasonText = el.querySelector('[data-testid="move-reason"]')?.textContent ?? '';
      return {
        kindIdx: text.indexOf(kindText),
        postedIdx: text.indexOf(postedText),
        checkedIdx: text.indexOf(checkedText),
        postedText,
        checkedText,
        reasonText,
      };
    });
    expect(order.kindIdx).toBe(0);
    expect(order.postedIdx).toBeGreaterThan(order.kindIdx);
    expect(order.checkedIdx).toBeGreaterThan(order.postedIdx);
    expect(order.postedText).toMatch(/^Posted: /);
    expect(order.checkedText).toMatch(/^checked /);
    expect(order.reasonText.length).toBeGreaterThan(5);
  }

  for (const kind of UNCONNECTED_KINDS) {
    await page.getByTestId(`view-${kind}`).click();
    await expect(page.getByTestId('reveal')).toHaveAttribute('data-step', 'alternatives');
    await expect(page.getByTestId('alternatives-panel')).toContainText('No source connected yet');
    await expect(page.getByTestId('alternatives-panel')).not.toContainText('Not checked: no source connected for projects');
    await expect(page.getByTestId('alternatives-panel')).toContainText('Not checked: no source connected for salary');
    expect(await page.getByTestId('best-roles').locator('article').count()).toBeGreaterThanOrEqual(1);
    await expect(page.getByTestId('best-roles')).not.toContainText('Open Storage Collective');
  }

  await page.getByTestId('view-study').click();
  await expect(page.getByTestId('alternatives-panel')).not.toContainText('No source connected yet');

  await page.getByTestId('view-skill').click();
  await expect(page.getByTestId('best-roles').locator('[data-testid="move-posted"]').first()).toHaveText('Posted: Unknown');

  await page.getByTestId('role-open').first().hover();
  await expect(page.getByTestId('dwell-status')).toContainText(/Posted.*checked/);
});

test('KD-11: empty, stale, or zero-match search enters alternatives with useful moves and honest unchecked lines', async ({ browser, page }) => {
  await page.goto('/');
  await answerQuestion(page, 'Registered nurse with 8 years in intensive care');
  await expect(page.getByTestId('reveal')).toHaveAttribute('data-step', 'alternatives');
  await expect(page.getByTestId('alternatives-panel')).toBeVisible();
  await expect(page.getByTestId('alternatives-panel')).toContainText('Not checked: no source connected for projects, collaborations or people. Study paths and skills come from your own words.');
  await expect(page.getByTestId('alternatives-panel')).toContainText('Not checked: no source connected for salary');
  expect(await page.getByTestId('best-roles').locator('article').count()).toBeGreaterThanOrEqual(1);

  const emptyCtx = await browser.newContext({ serviceWorkers: 'block' });
  const emptyPage = await emptyCtx.newPage();
  await emptyPage.route(/\/pool\.json/, route => route.fulfill({
    contentType: 'application/json',
    body: JSON.stringify({ version: 'empty-v1', checkedRange: { from: '2025-01-01T00:00:00Z', to: '2025-01-01T00:00:00Z' }, rows: [] }),
  }));
  await emptyPage.goto('/');
  await answerQuestion(emptyPage);
  await expect(emptyPage.getByTestId('reveal')).toHaveAttribute('data-step', 'alternatives');
  await expect(emptyPage.getByTestId('alternatives-panel')).toBeVisible();
  await expect(emptyPage.getByTestId('alternatives-panel')).toContainText('Not checked: no source connected for projects, collaborations or people. Study paths and skills come from your own words.');
  expect(await emptyPage.getByTestId('best-roles').locator('article').count()).toBeGreaterThanOrEqual(1);
  await emptyCtx.close();
});

test('KD-12, KD-20, KD-21: pack opens in move, field copy yields plain text, edits clear approval, tracking is opt-in with JSON export and delete', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.goto('/');
  await answerQuestion(page);

  expect(await page.evaluate(() => localStorage.length)).toBe(0);

  await page.getByTestId('view-listing').click();
  await page.getByTestId('role-open').first().click();
  await expect(page.getByTestId('reveal')).toHaveAttribute('data-step', 'destinationOpen.listing');
  await page.getByTestId('prepare-pack').click();
  await expect(page.getByTestId('direction-pack')).toBeVisible();

  const expectedText = await page.locator('[data-testid="pack-field-cv-emphasis"] textarea').inputValue();
  await page.getByTestId('copy-cv-emphasis').click();
  const clipboard = await page.evaluate(() => navigator.clipboard.readText());
  expect(clipboard).toBe(expectedText);
  expect(clipboard).not.toContain('Copy CV emphasis');

  await page.getByTestId('review-pack').click();
  await expect(page.getByTestId('approve-dialog')).toBeVisible();
  await page.getByTestId('approve-confirm').click();
  await expect(page.getByTestId('handoff-box')).toBeVisible();
  await expect(page.getByTestId('handoff-action')).toContainText('Open the employer');

  await page.locator('[data-testid="pack-field-intro-note"] textarea').fill('Updated note\nSecond line');
  await expect(page.getByTestId('handoff-box')).toHaveCount(0);
  await expect(page.getByTestId('review-pack')).toBeVisible();

  await page.getByTestId('review-pack').click();
  await page.getByTestId('approve-confirm').click();
  await page.getByTestId('record-person-word').click();
  await expect(page.getByTestId('track-box')).toBeVisible();
  await page.getByTestId('confirm-seen').click();
  await page.getByTestId('outcome-next').click();
  await expect(page.getByTestId('outcome-done')).toBeVisible();

  expect(await page.evaluate(() => localStorage.length)).toBe(0);

  await page.getByTestId('tracking-opt-in').click();
  expect(await page.evaluate(() => localStorage.length)).toBeGreaterThan(0);
  await expect(page.getByTestId('tracked-list')).toBeVisible();

  await page.getByTestId('tracking-export').click();
  await page.locator('[data-testid="tracking-json-preview"] summary').click();
  const exportedJson = await page.locator('[data-testid="tracking-json-preview"] pre').innerText();
  const parsed = JSON.parse(exportedJson) as { records: Array<{ outcome: string }> };
  expect(parsed.records.length).toBeGreaterThanOrEqual(1);
  expect(parsed.records[0]?.outcome).toBe('nextStage');

  await page.getByTestId('tracking-delete').click();
  expect(await page.evaluate(() => localStorage.length)).toBe(0);
  await expect(page.getByTestId('tracking-opt-in')).toBeVisible();
});

test('KD-14, KD-16, KD-17, KD-18, KD-19: privacy, stale demotion, same-org flagging, neutral flagged lines, Show results button, contextual prompt', async ({ page }) => {
  const requests: Request[] = [];
  page.on('request', r => requests.push(r));
  await page.route(/\/pool\.json/, route => route.fulfill({
    contentType: 'application/json',
    body: JSON.stringify({
      version: 'kd-test-v1',
      checkedRange: { from: '2026-12-20T00:00:00Z', to: '2026-12-20T00:00:00Z' },
      rows: [
        {
          id: 'stale-row',
          source: 'greenhouse',
          company: 'Oldworks',
          title: 'Senior Backend Engineer, Go',
          url: 'https://jobs.example.com/oldworks/1',
          location: 'Berlin, Germany',
          remote: 'onsite',
          region: 'EU',
          role_tags: ['backend', 'go'],
          seniority: 'senior',
          posted_at: '2026-05-01',
          status: 'open',
          status_checked_at: '2026-12-20T00:00:00Z',
        },
        {
          id: 'fresh-row',
          source: 'greenhouse',
          company: 'Beta Systems',
          title: 'Senior Backend Engineer, Go',
          url: 'https://jobs.example.com/beta/1',
          location: 'Berlin, Germany',
          remote: 'onsite',
          region: 'EU',
          role_tags: ['backend', 'go'],
          seniority: 'senior',
          posted_at: '2026-12-18',
          status: 'open',
          status_checked_at: '2026-12-20T00:00:00Z',
        },
        {
          id: 'beta-second',
          source: 'greenhouse',
          company: 'Beta Systems',
          title: 'Staff Backend Engineer, Postgres',
          url: 'https://jobs.example.com/beta/2',
          location: 'Berlin, Germany',
          remote: 'remote',
          region: 'EU',
          role_tags: ['backend', 'postgres'],
          seniority: 'staff',
          posted_at: null,
          status: 'open',
          status_checked_at: '2026-12-20T00:00:00Z',
        },
      ],
    }),
  }));

  await page.goto('/');
  await expect(page.getByTestId('about-cities')).toHaveCount(0);
  await expect(page.getByTestId('about-work-rights')).toHaveCount(0);

  await answerQuestion(page, `${DESCRIPTION} quietmarker`);
  const leaking = requests.filter(r => r.url().includes('quietmarker') || (r.postData() ?? '').includes('quietmarker'));
  expect(leaking).toHaveLength(0);

  await page.getByTestId('view-listing').click();
  const listingIds = await page.getByTestId('best-roles').locator('article').evaluateAll(els => els.map(e => e.getAttribute('data-move-id')));
  expect(listingIds).toEqual(['fresh-row', 'stale-row']);
  await expect(page.locator('[data-move-id="stale-row"] [data-testid="likely-stale"]')).toHaveText('Likely stale');

  await expect(page.locator('[data-testid^="context-prompt-"]')).toHaveCount(0);
  await page.locator('[data-move-id="fresh-row"] [data-testid="role-open"]').click();
  const contextPrompt = page.locator('[data-move-id="fresh-row"] [data-testid="role-detail"] [data-testid^="context-prompt-"]');
  await expect(contextPrompt).toBeVisible();
  await expect(contextPrompt.locator('button[type="submit"]')).toHaveText('Save');
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid^="context-prompt-"]')).toHaveCount(0);

  await expect(page.getByText('Hidden roles')).toHaveCount(0);
  await expect(page.getByTestId('flagged-section')).toBeVisible();
  await page.getByTestId('flagged-toggle').click();
  const sameOrgRow = page.locator('[data-flag-code="same-organisation"]').first();
  await expect(sameOrgRow).toBeVisible();
  await expect(sameOrgRow).toContainText('Needs your decision: second active move at Beta Systems');
  await expect(sameOrgRow).toContainText(/checked /);

  await sameOrgRow.getByTestId('flagged-keep').click();
  await expect(page.locator('[data-move-id="beta-second"] [data-testid="move-posted"]')).toHaveText('Posted: Unknown');

  await page.getByTestId('about-me-trigger').click();
  await expect(page.getByTestId('about-show-results')).toHaveText('Show results');
  await page.getByTestId('about-cities').fill('Stockholm');
  await page.getByTestId('about-show-results').click();
  await expect(page.getByTestId('flagged-section')).toBeVisible();
  await expect(page.getByText('Hidden roles')).toHaveCount(0);
});

test('KD-23 & KD-24: unconnected kinds show No source connected yet, fixture connectors open all six destinationOpen.<kind>, and empty types enter alternatives', async ({ browser, page }) => {
  await page.goto('/');
  await answerQuestion(page);

  for (const kind of ['listing', 'skill'] as const) {
    await page.getByTestId(`view-${kind}`).click();
    await expect(page.getByTestId('reveal')).toHaveAttribute('data-step', 'results');
    await page.getByTestId('role-open').first().click();
    await expect(page.getByTestId('reveal')).toHaveAttribute('data-step', `destinationOpen.${kind}`);
    await page.keyboard.press('Escape');
  }

  for (const kind of UNCONNECTED_KINDS) {
    await page.getByTestId(`view-${kind}`).click();
    await expect(page.getByTestId('reveal')).toHaveAttribute('data-step', 'alternatives');
    await expect(page.getByTestId('alternatives-panel')).toContainText('No source connected yet');
    expect(await page.getByTestId('best-roles').locator('article').count()).toBeGreaterThanOrEqual(1);
  }

  const fixtureMoves = fixtureCatalogMoves('2026-12-30');
  const connectedCtx = await browser.newContext();
  const connectedPage = await connectedCtx.newPage();
  await connectedPage.addInitScript(moves => {
    const w = window as unknown as { __kanithanjConnectors: unknown[] };
    w.__kanithanjConnectors = [{
      id: 'fixture-all-sources',
      name: 'Fixture Sources',
      kind: 'source',
      capabilities: ['pointing'],
      destinationKinds: ['project', 'collaboration', 'study', 'person'],
      asOf: '2026-12-30',
      reads: ['public'],
      writes: 'none',
      fetchMoves: () => ({ ok: true, asOf: '2026-12-30', data: moves }),
    }];
  }, fixtureMoves);
  await connectedPage.goto('/');
  await answerQuestion(connectedPage);

  for (const kind of ALL_KINDS) {
    await connectedPage.getByTestId(`view-${kind}`).click();
    await expect(connectedPage.getByTestId('reveal')).toHaveAttribute('data-step', 'results');
    await connectedPage.getByTestId('role-open').first().click();
    await expect(connectedPage.getByTestId('reveal')).toHaveAttribute('data-step', `destinationOpen.${kind}`);
    await connectedPage.keyboard.press('Escape');
  }
  await connectedCtx.close();

  for (const emptyKind of ['listing', 'skill'] as const) {
    const emptyCtx = await browser.newContext();
    const emptyPage = await emptyCtx.newPage();
    await emptyPage.addInitScript(k => {
      (window as unknown as { __kanithanjEmptyKinds: string[] }).__kanithanjEmptyKinds = [k];
    }, emptyKind);
    await emptyPage.goto('/');
    await answerQuestion(emptyPage);
    await emptyPage.getByTestId(`view-${emptyKind}`).click();
    await expect(emptyPage.getByTestId('reveal')).toHaveAttribute('data-step', 'alternatives');
    expect(await emptyPage.getByTestId('best-roles').locator('article').count()).toBeGreaterThanOrEqual(1);
    const other = emptyKind === 'listing' ? 'skill' : 'listing';
    await emptyPage.getByTestId(`view-${other}`).click();
    await expect(emptyPage.getByTestId('reveal')).toHaveAttribute('data-step', 'results');
    await emptyCtx.close();
  }

  const singleConnCtx = await browser.newContext();
  const singleConnPage = await singleConnCtx.newPage();
  await singleConnPage.addInitScript(() => {
    const w = window as unknown as { __kanithanjConnectors: unknown[] };
    w.__kanithanjConnectors = [{
      id: 'test-proj-conn',
      name: 'Test Projects',
      kind: 'source',
      capabilities: ['pointing'],
      destinationKinds: ['project'],
      asOf: '2026-12-30',
      reads: ['public'],
      writes: 'none',
      fetchMoves: () => ({
        ok: true,
        asOf: '2026-12-30',
        data: [{
          id: 'conn:p1',
          kind: 'project',
          title: 'Connector project move',
          source: 'Test Projects',
          postedAt: '2026-12-28',
          checkedAt: '2026-12-30',
          reason: 'From an optional connector.',
          organisation: 'Connector Guild',
          url: 'https://example.com/project',
        }],
      }),
    }];
  });
  await singleConnPage.goto('/');
  await answerQuestion(singleConnPage);
  await singleConnPage.getByTestId('view-project').click();
  await expect(singleConnPage.getByTestId('best-roles')).toContainText('Connector project move');
  await singleConnPage.getByTestId('role-open').first().click();
  await expect(singleConnPage.getByTestId('reveal')).toHaveAttribute('data-step', 'destinationOpen.project');
  await singleConnCtx.close();
});

test('KD-26: light only under light, dark, stored dark preference, all routes and offline service worker', async ({ page, context }) => {
  await page.addInitScript(() => {
    localStorage.setItem('theme', 'dark');
    localStorage.setItem('color-scheme', 'dark');
  });

  const readSurface = (p: Page) => p.evaluate(() => {
    const toRgb = (css: string) => {
      const c = document.createElement('canvas');
      c.width = 1;
      c.height = 1;
      const ctx = c.getContext('2d')!;
      ctx.fillStyle = css;
      ctx.fillRect(0, 0, 1, 1);
      const [r, g, b] = ctx.getImageData(0, 0, 1, 1).data;
      return `rgb(${r}, ${g}, ${b})`;
    };
    const style = getComputedStyle(document.documentElement);
    return {
      scheme: style.colorScheme,
      bg: toRgb(style.backgroundColor),
      fg: toRgb(style.color),
    };
  });

  for (const scheme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    for (const path of ['/', '/compare', '/privacy']) {
      await page.goto(path);
      const colors = await readSurface(page);
      expect(colors.scheme, `${path} under ${scheme}`).toBe('light');
      expect(colors.bg, `${path} bg under ${scheme}`).toBe('rgb(248, 250, 252)');
      expect(colors.fg, `${path} fg under ${scheme}`).toBe('rgb(20, 27, 36)');
    }
  }

  await page.emulateMedia({ colorScheme: 'dark' });
  await page.goto('/');
  await page.evaluate(async () => { await navigator.serviceWorker.ready; });
  await page.reload();
  await page.waitForFunction(() => navigator.serviceWorker.controller !== null);
  await context.setOffline(true);
  await page.reload();
  const offlineColors = await readSurface(page);
  expect(offlineColors.scheme).toBe('light');
  expect(offlineColors.bg).toBe('rgb(248, 250, 252)');
  await context.setOffline(false);
});
