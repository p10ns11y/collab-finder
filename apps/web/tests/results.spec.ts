import { expect, test, type Page } from '@playwright/test';
import { STALE_DAYS } from '../../../packages/core/src/index.ts';

const DESCRIPTION = 'Senior backend engineer, Go and Postgres, distributed systems';

const luminance = (hex: string) => {
  const n = hex.replace('#', '');
  const rgb = [0, 2, 4].map(i => {
    const c = parseInt(n.slice(i, i + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * rgb[0]! + 0.7152 * rgb[1]! + 0.0722 * rgb[2]!;
};
const contrast = (a: string, b: string) => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi! + 0.05) / (lo! + 0.05);
};
const toHex = (css: string) => {
  const m = css.match(/rgba?\((\d+),\s*(\d+),\s*(\d+)/);
  if (!m) return css;
  return `#${[m[1], m[2], m[3]].map(x => Number(x).toString(16).padStart(2, '0')).join('')}`;
};
const rgbOf = (page: Page, css: string) => page.evaluate(color => {
  const canvas = document.createElement('canvas');
  canvas.width = 1;
  canvas.height = 1;
  const ctx = canvas.getContext('2d');
  if (!ctx) return color;
  ctx.fillStyle = color;
  ctx.fillRect(0, 0, 1, 1);
  const [r, g, b] = ctx.getImageData(0, 0, 1, 1).data;
  return `rgb(${r}, ${g}, ${b})`;
}, css);

const noOverflow = async (page: Page) => {
  const box = await page.evaluate(() => ({ scroll: document.documentElement.scrollWidth, client: document.documentElement.clientWidth, y: window.scrollY }));
  expect(box.scroll).toBeLessThanOrEqual(box.client + 1);
  expect(box.y).toBe(0);
};

const sharedColumnEdges = async (page: Page) => {
  const edges = await page.locator('[data-column]').evaluateAll(els => els.map(el => {
    const r = el.getBoundingClientRect();
    return { name: el.getAttribute('data-column'), l: Math.round(r.left), r: Math.round(r.right) };
  }));
  expect(edges.length).toBeGreaterThanOrEqual(3);
  const left = edges[0]!.l;
  const right = edges[0]!.r;
  for (const edge of edges) {
    expect(Math.abs(edge.l - left), `${edge.name} left`).toBeLessThanOrEqual(1);
    expect(Math.abs(edge.r - right), `${edge.name} right`).toBeLessThanOrEqual(1);
  }
};

const noDetailOverlap = async (page: Page) => {
  const detail = await page.getByTestId('role-detail').boundingBox();
  expect(detail).toBeTruthy();
  const cards = await page.getByTestId('role-open').evaluateAll(els => els.map(el => {
    const r = el.getBoundingClientRect();
    return { t: r.top, l: r.left, b: r.bottom, r: r.right, name: (el.textContent ?? '').trim().slice(0, 40) };
  }));
  for (const card of cards) {
    const hit = detail!.x < card.r - 1 && detail!.x + detail!.width > card.l + 1 && detail!.y < card.b - 1 && detail!.y + detail!.height > card.t + 1;
    expect(hit, `detail overlaps ${card.name}`).toBe(false);
  }
};

const noOverlap = async (page: Page) => {
  const boxes = await page.getByTestId('reveal').locator('button, a, textarea, input').evaluateAll(els =>
    els.filter(el => (el as HTMLElement).offsetParent !== null).map(el => {
      const r = el.getBoundingClientRect();
      return { t: r.top, l: r.left, b: r.bottom, r: r.right, name: (el.textContent ?? el.tagName).trim().slice(0, 40) };
    }));
  for (let i = 0; i < boxes.length; i++) {
    for (let j = i + 1; j < boxes.length; j++) {
      const a = boxes[i]!;
      const b = boxes[j]!;
      const hit = a.l < b.r - 1 && a.r > b.l + 1 && a.t < b.b - 1 && a.b > b.t + 1;
      expect(hit, `${a.name} overlaps ${b.name}`).toBe(false);
    }
  }
};

for (const [name, width, height] of [['desktop', 1280, 800], ['phone', 390, 844]] as const) {
  test(`direction screen at ${width}x${height}: fit, overflow, overlap, keyboard, contrast`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await page.goto('/');
    const question = page.getByRole('heading', { name: 'What work have you been doing?' });
    const find = page.getByTestId('find-roles');
    await expect(question).toBeVisible();
    await expect(question).toBeInViewport({ ratio: 1 });
    await expect(find).toBeInViewport({ ratio: 1 });
    await expect(page.getByRole('link', { name: 'Show all options' })).toBeVisible();
    await noOverflow(page);
    await noOverlap(page);
    await sharedColumnEdges(page);

    const beforeContrast = await page.evaluate(() => {
      const text = document.querySelector('h2');
      const muted = document.querySelector('.text-muted');
      const button = document.querySelector('[data-testid="find-roles"]');
      const field = document.querySelector('textarea');
      const bg = getComputedStyle(document.documentElement).backgroundColor;
      return {
        text: text ? getComputedStyle(text).color : '',
        muted: muted ? getComputedStyle(muted).color : '',
        buttonBg: button ? getComputedStyle(button).backgroundColor : '',
        buttonFg: button ? getComputedStyle(button).color : '',
        fieldBorder: field ? getComputedStyle(field).borderTopColor : '',
        bg,
      };
    });
    const hex = async (css: string) => toHex(await rgbOf(page, css));
    expect(contrast(await hex(beforeContrast.text), await hex(beforeContrast.bg))).toBeGreaterThanOrEqual(4.5);
    expect(contrast(await hex(beforeContrast.muted), await hex(beforeContrast.bg))).toBeGreaterThanOrEqual(4.5);
    expect(contrast(await hex(beforeContrast.buttonFg), await hex(beforeContrast.buttonBg))).toBeGreaterThanOrEqual(4.5);
    expect(contrast(await hex(beforeContrast.buttonBg), await hex(beforeContrast.bg))).toBeGreaterThanOrEqual(3);
    expect(contrast(await hex(beforeContrast.fieldBorder), await hex(beforeContrast.bg))).toBeGreaterThanOrEqual(3);

    await page.getByTestId('free-text').fill(DESCRIPTION);
    await find.click();
    await expect(page.getByTestId('direction-sentence')).toBeVisible();
    await expect(page.getByTestId('free-text')).toHaveCount(0);
    const first = page.getByTestId('role-open').first();
    await expect(first).toBeVisible();
    await noOverflow(page);

    await first.focus();
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('role-detail')).toBeVisible();
    await expect(page.getByTestId('prepare-pack')).toBeVisible();
    await expect(first).toHaveAttribute('aria-expanded', 'true');
    const title = (await first.locator('span').first().innerText()).split('\n')[0]!;
    expect(await page.getByTestId('best-roles').getByText(title, { exact: true }).count()).toBe(1);
    await noDetailOverlap(page);
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('role-detail')).toHaveCount(0);
    await expect(first).toHaveAttribute('aria-expanded', 'false');
    await sharedColumnEdges(page);
    expect(name).toBeTruthy();
  });
}

test('optional score trace sits inside a details disclosure and hides zero rounding', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/');
  await page.getByTestId('free-text').fill('Senior full-stack engineer, TypeScript and React, 8 years');
  await page.getByTestId('find-roles').click();
  await expect(page.getByTestId('best-roles')).toBeVisible();
  await page.getByTestId('view-listing').click();
  if (await page.getByTestId('show-more').count()) await page.getByTestId('show-more').click();
  const cards = page.getByTestId('role-open');
  const n = await cards.count();
  let sawZero = false;
  for (let i = 0; i < n; i++) {
    await cards.nth(i).click();
    const detail = page.getByTestId('role-detail');
    await expect(detail).toBeVisible();
    await expect(page.getByTestId('score-trace')).toBeHidden();
    const summary = detail.locator('summary');
    if (await summary.count()) {
      await summary.click();
      await expect(page.getByTestId('score-trace')).toBeVisible();
      const rounding = Number(await detail.getAttribute('data-rounding'));
      if (rounding === 0) {
        await expect(page.getByTestId('trace-rounding')).toHaveCount(0);
        sawZero = true;
      }
    }
    await page.keyboard.press('Escape');
    if (sawZero) break;
  }
  expect(sawZero).toBe(true);
});

test('default results path merges last-checked date, posting dates, and stale warning into the banner', async ({ page, request }) => {
  const head = await (await request.get('/pool.json')).json() as { checkedRange: { from: string; to: string }; rows?: Array<{ id: string; posted_at: string | null }>; shards?: string[] };
  const rows = head.shards
    ? (await Promise.all(head.shards.map(async f => ((await (await request.get(`/${f}`)).json()) as { rows: Array<{ id: string; posted_at: string | null }> }).rows))).flat()
    : (head.rows ?? []);
  const checked = head.checkedRange.to.slice(0, 10);
  const ageDays = Math.max(0, Math.floor((Date.now() - Date.parse(head.checkedRange.to)) / 864e5));
  await page.goto('/');
  await page.getByTestId('free-text').fill(DESCRIPTION);
  await page.getByTestId('find-roles').click();
  await expect(page.getByTestId('results')).toBeVisible();
  await expect(page.getByTestId('results-freshness')).toHaveCount(0);
  const shownIds = await page.getByTestId('best-roles').locator('[data-posting-id]').evaluateAll(els => els.map(el => el.getAttribute('data-posting-id')));
  const posted = [...new Set(shownIds.flatMap(id => {
    const row = rows.find(r => r.id === id);
    return row?.posted_at ? [row.posted_at.slice(0, 10)] : [];
  }))].sort();
  if (ageDays > STALE_DAYS) {
    const banner = page.getByTestId('stale-warning');
    await expect(banner).toBeVisible();
    await expect(banner).toContainText(`Stale data: last checked ${checked} (${ageDays} days ago).`);
    if (posted.length === 1) await expect(banner).toContainText(`Posting dated ${posted[0]}.`);
    else if (posted.length > 1) await expect(banner).toContainText(`Postings dated ${posted[0]} to ${posted[posted.length - 1]}.`);
    await expect(banner).toContainText('Confirm each is still open before you submit.');
  } else {
    await expect(page.getByTestId('stale-warning')).toHaveCount(0);
  }
});

test('opened move shows real fit points, places instruction next to Prepare pack, and handles moves without overlap', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/');
  await page.getByTestId('free-text').fill('Senior full-stack engineer, TypeScript and React, 8 years');
  await page.getByTestId('find-roles').click();
  await page.getByTestId('view-listing').click();
  await page.getByTestId('role-open').first().click();

  const detail = page.getByTestId('role-detail');
  await expect(detail).toBeVisible();
  const fitPoints = detail.getByTestId('fit-points');
  await expect(fitPoints).toBeVisible();
  await expect(fitPoints).toContainText(/full-stack|React|TypeScript/i);
  await expect(fitPoints).not.toContainText('Review your CV emphasis');
  const nextStep = detail.getByTestId('next-step');
  await expect(nextStep).toContainText('Review your CV emphasis');
  const [btnBox, stepBox] = await Promise.all([
    detail.getByTestId('prepare-pack').boundingBox(),
    nextStep.boundingBox(),
  ]);
  expect(btnBox && stepBox).toBeTruthy();
  expect(Math.abs(stepBox!.y - btnBox!.y)).toBeLessThanOrEqual(48);

  await page.getByTestId('change-direction').click();
  await page.getByTestId('free-text').fill('Registered nurse with 8 years in intensive care');
  await page.getByTestId('find-roles').click();
  await page.getByTestId('role-open').first().click();
  await expect(page.getByTestId('role-detail').getByTestId('fit-empty')).toHaveText('No overlap data for this move.');
  await expect(page.getByTestId('role-detail').getByTestId('fit-points')).toHaveCount(0);
});

test('stage rail stays on a single row at 390 and 320 px without page overflow', async ({ page }) => {
  for (const [width, height] of [[390, 844], [320, 568]] as const) {
    await page.setViewportSize({ width, height });
    await page.goto('/');
    await page.getByTestId('free-text').fill(DESCRIPTION);
    await page.getByTestId('find-roles').click();
    await expect(page.getByTestId('results')).toBeVisible();
    await noOverflow(page);
    const layout = await page.evaluate(() => {
      const items = [...document.querySelectorAll('[data-testid="stage-line"] li')];
      const tops = items.map(el => Math.round(el.getBoundingClientRect().top));
      const rail = document.querySelector('[data-testid="stage-line"] ol')!;
      return {
        count: items.length,
        rows: new Set(tops).size,
        overflowX: getComputedStyle(rail).overflowX,
      };
    });
    expect(layout.count, `six stages at ${width}`).toBe(6);
    expect(layout.rows, `single row at ${width}`).toBe(1);
    expect(layout.overflowX, `native sideways scroll at ${width}`).toBe('auto');
  }
});

test('an opened move shows its title once and aria-expanded flips', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/');
  await page.getByTestId('free-text').fill(DESCRIPTION);
  await page.getByTestId('find-roles').click();
  const first = page.getByTestId('role-open').first();
  await expect(first).toBeVisible();
  await expect(first).toHaveAttribute('aria-expanded', 'false');
  const panel = await first.getAttribute('aria-controls');
  expect(panel).toBeTruthy();
  const title = (await first.locator('span').first().innerText()).split('\n')[0]!;
  await first.click();
  await expect(first).toHaveAttribute('aria-expanded', 'true');
  await expect(page.locator(`#${panel}`)).toBeVisible();
  expect(await page.getByTestId('best-roles').getByText(title, { exact: true }).count()).toBe(1);
  await first.click();
  await expect(first).toHaveAttribute('aria-expanded', 'false');
  await expect(page.getByTestId('role-detail')).toHaveCount(0);
});
