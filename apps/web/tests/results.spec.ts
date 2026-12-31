import { expect, test, type Page } from '@playwright/test';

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
  test(`results screen at ${width}x${height}: fit, overflow, overlap, keyboard, contrast`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await page.goto('/');
    const question = page.getByRole('heading', { name: 'What work have you been doing?' });
    const find = page.getByTestId('find-roles');
    await expect(question).toBeVisible();
    await expect(question).toBeInViewport({ ratio: 1 });
    await expect(find).toBeInViewport({ ratio: 1 });
    await noOverflow(page);
    await noOverlap(page);

    await page.getByTestId('free-text').fill(DESCRIPTION);
    await find.click();
    const first = page.getByTestId('role-open').first();
    await expect(first).toBeVisible();
    await expect(first).toBeInViewport({ ratio: 0.6 });
    await noOverflow(page);

    await page.keyboard.press('Tab');
    await first.focus();
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('score-trace')).toBeVisible();
    await expect(page.getByRole('link', { name: 'Open posting' })).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('score-trace')).toHaveCount(0);

    const sample = await page.evaluate(() => {
      const text = document.querySelector('h2');
      const muted = document.querySelector('.text-text-muted');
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
    expect(contrast(await hex(sample.text), await hex(sample.bg))).toBeGreaterThanOrEqual(4.5);
    expect(contrast(await hex(sample.muted), await hex(sample.bg))).toBeGreaterThanOrEqual(4.5);
    expect(contrast(await hex(sample.buttonFg), await hex(sample.buttonBg))).toBeGreaterThanOrEqual(4.5);
    expect(contrast(await hex(sample.buttonBg), await hex(sample.bg))).toBeGreaterThanOrEqual(3);
    expect(contrast(await hex(sample.fieldBorder), await hex(sample.bg))).toBeGreaterThanOrEqual(3);
    expect(name).toBeTruthy();
  });
}
