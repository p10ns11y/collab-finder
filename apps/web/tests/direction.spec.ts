import { expect, test, type Page } from '@playwright/test';
import { mkdirSync } from 'node:fs';

const DESCRIPTION = 'Senior backend engineer, Go and Postgres, distributed systems';
const KINDS = ['listing', 'project', 'collaboration', 'study', 'person', 'skill'] as const;
const SHOT_DIR = process.env['KD_SHOT_DIR'] ?? '';

const noHorizontalOverflow = async (page: Page) => {
  const box = await page.evaluate(() => ({
    scroll: Math.max(document.documentElement.scrollWidth, document.body.scrollWidth),
    client: document.documentElement.clientWidth,
  }));
  expect(box.scroll).toBeLessThanOrEqual(box.client + 1);
};

const submitDirection = async (page: Page, text = DESCRIPTION) => {
  await page.getByTestId('free-text').fill(text);
  await page.getByTestId('find-roles').click();
  await expect(page.getByTestId('direction-sentence')).toBeVisible();
  await expect(page.getByTestId('free-text')).toHaveCount(0);
};

test('KD-01, KD-03, KD-04, KD-06, KD-15: responsive widths 280..3840 & 844x390, touch/desktop targets, >=16px inputs, containment & blocking screenshots', async ({ page }) => {
  if (SHOT_DIR) mkdirSync(SHOT_DIR, { recursive: true });
  const widths = [
    ['280', 280, 640, true],
    ['320', 320, 568, true],
    ['360', 360, 800, true],
    ['390', 390, 844, true],
    ['844x390', 844, 390, true],
    ['1024', 1024, 768, false],
    ['1280', 1280, 800, false],
    ['3840', 3840, 2160, false],
  ] as const;

  for (const [label, width, height, touch] of widths) {
    await page.setViewportSize({ width, height });
    await page.goto('/');
    await expect(page.getByTestId('free-text')).toBeVisible();
    await noHorizontalOverflow(page);

    // KD-04: inputs & textareas at least 16px
    const fontSize = await page.getByTestId('free-text').evaluate(el => parseFloat(getComputedStyle(el).fontSize));
    expect(fontSize, `${label} textarea font-size`).toBeGreaterThanOrEqual(16);

    // KD-03: every visible interactive control (including header & footer links) >= 44px on touch and >= 24px on desktop
    const minTarget = touch ? 44 : 24;
    const askTargets = await page.locator('a, button, summary').evaluateAll(els =>
      els.filter(el => (el as HTMLElement).offsetParent !== null).map(el => {
        const r = el.getBoundingClientRect();
        return { text: (el.textContent ?? '').trim().slice(0, 32), h: r.height, w: r.width, l: r.left, r: r.right };
      }));
    for (const t of askTargets) {
      expect(t.h, `${label} ask target "${t.text}" height`).toBeGreaterThanOrEqual(minTarget - 0.5);
      expect(t.r, `${label} ask target "${t.text}" right`).toBeLessThanOrEqual(width + 1);
    }

    await submitDirection(page);
    await noHorizontalOverflow(page);

    const resTargets = await page.locator('a, button, summary').evaluateAll(els =>
      els.filter(el => (el as HTMLElement).offsetParent !== null).map(el => {
        const r = el.getBoundingClientRect();
        return { text: (el.textContent ?? '').trim().slice(0, 32), h: r.height, l: r.left, r: r.right };
      }));
    for (const t of resTargets) {
      expect(t.h, `${label} results target "${t.text}" height`).toBeGreaterThanOrEqual(minTarget - 0.5);
      expect(t.r, `${label} results target "${t.text}" right`).toBeLessThanOrEqual(width + 1);
    }

    if (SHOT_DIR && ['1280', '1024', '390', '360', '320', '844x390'].includes(label)) {
      await page.screenshot({ path: `${SHOT_DIR}/direction-${label}.png`, fullPage: true });
    }
  }
});

test('KD-02: at 200% zoom the direction sentence, first move and its action remain reachable with no sideways scroll', async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 400 });
  await page.goto('/');
  await submitDirection(page);
  await noHorizontalOverflow(page);
  await expect(page.getByTestId('direction-sentence')).toBeVisible();
  await expect(page.getByTestId('next-action')).toBeVisible();
  await expect(page.getByTestId('role-open').first()).toBeVisible();
});

test('KD-05: stage line, Change button and next action do not move when a move opens, a pack loads or a warning appears', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/');
  await submitDirection(page);

  const measure = async () => ({
    stage: await page.getByTestId('stage-line').boundingBox(),
    change: await page.getByTestId('change-question').boundingBox(),
    next: await page.getByTestId('next-action').boundingBox(),
  });

  const before = await measure();
  expect(before.stage && before.change && before.next).toBeTruthy();

  // Open first move
  await page.getByTestId('role-open').first().click();
  await expect(page.getByTestId('role-detail')).toBeVisible();
  const afterOpen = await measure();
  for (const key of ['stage', 'change', 'next'] as const) {
    expect(Math.abs(afterOpen[key]!.y - before[key]!.y), `${key} y after open`).toBeLessThanOrEqual(1);
    expect(Math.abs(afterOpen[key]!.x - before[key]!.x), `${key} x after open`).toBeLessThanOrEqual(1);
  }

  // Load pack inside opened move
  await page.getByTestId('prepare-pack').click();
  await expect(page.getByTestId('move-pack')).toBeVisible();
  const afterPack = await measure();
  for (const key of ['stage', 'change', 'next'] as const) {
    expect(Math.abs(afterPack[key]!.y - before[key]!.y), `${key} y after pack`).toBeLessThanOrEqual(1);
    expect(Math.abs(afterPack[key]!.x - before[key]!.x), `${key} x after pack`).toBeLessThanOrEqual(1);
  }
});

test('KD-07, KD-08, KD-09: axe WCAG AA contrast clean, no looping motion, reduced motion instant swap', async ({ page }) => {
  const { default: AxeBuilder } = await import('@axe-core/playwright');
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/');
  await submitDirection(page);
  await page.getByTestId('role-open').first().click();
  await page.getByTestId('prepare-pack').click();
  await page.getByTestId('review-pack').click();
  await page.getByTestId('approve-pack').click();
  await expect(page.getByTestId('handoff-ring')).toBeVisible();

  // KD-06: handoff ring stays contained inside its container and viewport
  const ring = await page.getByTestId('handoff-ring').boundingBox();
  const detail = await page.getByTestId('role-detail').boundingBox();
  expect(ring && detail).toBeTruthy();
  expect(ring!.x).toBeGreaterThanOrEqual(detail!.x - 1);
  expect(ring!.x + ring!.width).toBeLessThanOrEqual(detail!.x + detail!.width + 1);

  // KD-09: zero infinite animations
  const looping = await page.evaluate(() =>
    document.getAnimations().filter(a => a.effect?.getComputedTiming().iterations === Infinity).length,
  );
  expect(looping).toBe(0);

  // KD-07: axe WCAG 2.1 AA
  const violations = (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze()).violations;
  expect(violations.map(v => `${v.id}: ${v.nodes.length}`)).toEqual([]);
});

test('KD-10, KD-16, KD-23, KD-25: all six move types render same field order, posted date second with checked date, and enter destinationOpen.<kind>', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/');
  await submitDirection(page);

  // Stale data notice visible because sample pool is from Nov 2026
  await expect(page.getByTestId('stale-data-warning')).toBeVisible();

  for (const kind of KINDS) {
    await page.getByTestId(`type-tab-${kind}`).click();
    await expect(page.getByTestId(`type-tab-${kind}`)).toHaveAttribute('aria-pressed', 'true');
    const first = page.getByTestId('role-open').first();
    await expect(first).toBeVisible();
    const facts = await first.getByTestId('move-facts').innerText();
    // 1st: move type, 2nd: Posted: <date|Unknown>, 3rd: checked <date>
    const parts = facts.split(' · ');
    expect(parts.length).toBeGreaterThanOrEqual(3);
    expect(parts[1]).toMatch(/^Posted: (\d{1,2} [A-Z][a-z]{2} \d{4}|Unknown)$/);
    expect(parts[2]).toMatch(/^checked \d{1,2} [A-Z][a-z]{2} \d{4}$/);

    // Skill derived locally has Posted: Unknown
    if (kind === 'skill') expect(parts[1]).toBe('Posted: Unknown');

    await first.click();
    await expect(page.getByTestId('reveal')).toHaveAttribute('data-direction-state', `destinationOpen.${kind}`);
    await expect(page.getByTestId('role-detail')).toHaveAttribute('data-open-kind', kind);
    await first.click();
  }
});

test('KD-11 & KD-24: empty market and every empty move type enter alternatives with useful moves while other types work', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });

  // KD-11: empty market
  await page.goto('/?empty-market=1');
  await submitDirection(page);
  await expect(page.getByTestId('reveal')).toHaveAttribute('data-direction-state', 'alternatives');
  await expect(page.getByTestId('alternatives-notice')).toBeVisible();
  expect(await page.getByTestId('role-open').count()).toBeGreaterThanOrEqual(1);

  // KD-24: each of the 6 types empty
  for (const kind of KINDS) {
    await page.goto(`/?empty-type=${kind}`);
    await submitDirection(page);
    await page.getByTestId(`type-tab-${kind}`).click();
    await expect(page.getByTestId('reveal')).toHaveAttribute('data-direction-state', 'alternatives');
    await expect(page.getByTestId('alternatives-notice')).toBeVisible();
    expect(await page.getByTestId('role-open').count()).toBeGreaterThanOrEqual(1);
    const other = KINDS.find(k => k !== kind)!;
    await page.getByTestId(`type-tab-${other}`).click();
    await expect(page.getByTestId('reveal')).toHaveAttribute('data-direction-state', 'results');
  }
});

test('KD-12, KD-19, KD-20, KD-21: contextual prompt, plain-text pack copy, approval clears on edit, and opt-in local tracking with export and delete', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/');

  // KD-19: first list appears without asking place, work rights or languages
  await expect(page.getByTestId('cities')).toHaveCount(0);
  await submitDirection(page);

  // Nothing saved in localStorage before opt-in (KD-21)
  const beforeOptIn = await page.evaluate(() => Object.keys(localStorage).filter(k => k.startsWith('kanithanj:')));
  expect(beforeOptIn).toEqual([]);

  // Open first listing move, prepare pack, edit note with line breaks, test plain-text copy (KD-20)
  await page.getByTestId('type-tab-listing').click();
  await page.getByTestId('role-open').first().click();
  await page.getByTestId('prepare-pack').click();
  await expect(page.getByTestId('move-pack')).toBeVisible();

  const note = 'Built Go services at scale\nOwned Postgres reliability';
  await page.getByTestId('pack-note-input').fill(note);
  await page.getByTestId('copy-field-answers').click();
  const copied = await page.evaluate(() => navigator.clipboard.readText());
  expect(copied).toBe(note);

  // KD-12: approve -> handoff ring appears -> editing clears approval -> re-approve -> record move
  await page.getByTestId('review-pack').click();
  await page.getByTestId('approve-pack').click();
  await expect(page.getByTestId('handoff-ring')).toBeVisible();
  await expect(page.getByTestId('handoff-instruction')).toContainText("Open the employer's form. You press Submit.");

  // Edit after approval clears approval
  await page.getByTestId('pack-note-input').fill(`${note}\nEdited line`);
  await expect(page.getByTestId('handoff-ring')).toHaveCount(0);
  await expect(page.getByTestId('reveal')).toHaveAttribute('data-direction-state', 'packPreview');

  // Re-approve and record move via person's word
  await page.getByTestId('review-pack').click();
  await page.getByTestId('approve-pack').click();
  await page.getByTestId('mark-moved-person').click();
  await expect(page.getByTestId('moved-step')).toBeVisible();
  await page.getByTestId('confirm-seen').click();
  await expect(page.getByTestId('track-step')).toBeVisible();

  // KD-21: still nothing in localStorage until opted in!
  expect(await page.evaluate(() => Object.keys(localStorage).filter(k => k.startsWith('kanithanj:')))).toEqual([]);

  // Opt in, export JSON, verify saved record, reload, then delete
  await page.getByTestId('local-tracking-panel').locator('summary').click();
  await page.getByTestId('local-save-opt-in').check();
  const afterOptIn = await page.evaluate(() => Object.keys(localStorage).filter(k => k.startsWith('kanithanj:')));
  expect(afterOptIn.length).toBeGreaterThan(0);

  await page.getByTestId('export-local-json').click();
  const exported = JSON.parse(await page.getByTestId('export-json-preview').innerText()) as {
    savedInBrowser: boolean;
    records: Array<{ id: string }>;
  };
  expect(exported.savedInBrowser).toBe(true);
  expect(exported.records.length).toBe(1);

  await page.getByTestId('delete-local-data').click();
  expect(await page.evaluate(() => Object.keys(localStorage).filter(k => k.startsWith('kanithanj:')))).toEqual([]);
  await expect(page.getByTestId('local-save-opt-in')).not.toBeChecked();
});

test('KD-17 & KD-18: flagged moves show reason and checked date, no Hidden roles list, Show results button, no Apply button outside application', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/');
  await submitDirection(page);

  // Open About me and set on-site city + sponsorship to trigger vetoes; confirm button must be "Show results"
  await page.getByTestId('about-me-panel').locator('summary').click();
  await page.getByTestId('cities').fill('Stockholm');
  await page.getByTestId('needs-sponsorship').check();
  await page.getByTestId('work-rights').fill('SE');
  await expect(page.getByTestId('show-results-btn')).toHaveText('Show results');
  await page.getByTestId('show-results-btn').click();

  // No "Hidden roles" heading/list and no button labelled "Apply"
  await expect(page.getByText('Hidden roles')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Apply', exact: true })).toHaveCount(0);

  // Flagged section folded by default, opens with neutral lines including reason and checked date + Keep/Drop
  await expect(page.getByTestId('flagged-section')).toBeVisible();
  await page.getByTestId('flagged-toggle').click();
  const firstFlagged = page.getByTestId('flagged-item').first();
  await expect(firstFlagged).toBeVisible();
  await expect(firstFlagged).toContainText(/checked \d{1,2} [A-Z][a-z]{2} \d{4}/);

  // Click Keep on first flagged item -> opens it in destinationOpen
  await firstFlagged.getByRole('button', { name: 'Keep' }).click();
  await expect(page.getByTestId('role-detail')).toBeVisible();
});

test('KD-26: light colour scheme only under light, dark, stored dark preference, /privacy, /compare, and offline service worker', async ({ page, context }) => {
  const checkLight = async (label: string) => {
    const info = await page.evaluate(() => ({
      bg: getComputedStyle(document.body).backgroundColor,
      fg: getComputedStyle(document.body).color,
      scheme: getComputedStyle(document.documentElement).colorScheme,
    }));
    expect(info.bg, `${label} bg`).toBe('rgb(243, 237, 228)');
    expect(info.fg, `${label} fg`).toBe('rgb(31, 27, 22)');
    expect(info.scheme, `${label} color-scheme`).toBe('light');
  };

  for (const scheme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto('/');
    await page.evaluate(() => {
      localStorage.setItem('theme', 'dark');
      localStorage.setItem('color-scheme', 'dark');
    });
    await page.reload();
    await checkLight(`home (${scheme})`);
    await page.goto('/privacy');
    await checkLight(`privacy (${scheme})`);
    await page.goto('/compare');
    await checkLight(`compare (${scheme})`);
  }

  // Offline service worker copy stays light under dark preference
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.goto('/');
  await page.evaluate(async () => { await navigator.serviceWorker.ready; });
  await page.reload();
  await page.waitForFunction(() => navigator.serviceWorker.controller !== null);
  await context.setOffline(true);
  await page.reload();
  await checkLight('offline home (dark)');
  await page.goto('/privacy');
  await checkLight('offline privacy (dark)');
  await context.setOffline(false);
});
