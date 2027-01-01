import { expect, test, type Page } from '@playwright/test';

const DESCRIPTION = 'Senior backend engineer with Go and Postgres, distributed systems';

type Answer = {
  stateVersion: number;
  error?: string;
  moves?: Array<{ id: string; title: string; company: string; kind: string }>;
  roleId?: string;
  title?: string;
  company?: string;
};

type ModelContext = {
  getTools(): Promise<Array<{ name: string }>>;
  executeTool(tool: { name: string }, input: Record<string, unknown>): Promise<string>;
};

const invoke = async (name: string, input: Record<string, unknown>): Promise<Answer> => {
  const ctx = (document as Document & { modelContext?: ModelContext }).modelContext;
  if (!ctx) throw new Error('modelContext missing');
  const tool = (await ctx.getTools()).find(t => t.name === name);
  if (!tool) throw new Error(`missing ${name}`);
  return JSON.parse(await ctx.executeTool(tool, input)) as Answer;
};

const call = (page: Page, name: string, input: Record<string, unknown>) =>
  page.evaluate(async ({ source, name, input }) => (await (0, eval)(`(${source})`)(name, input)) as Answer, { source: invoke.toString(), name, input });

const toolsReady = (page: Page) =>
  expect.poll(() => page.evaluate(async () => {
    const ctx = (document as Document & { modelContext?: { getTools(): Promise<Array<{ name: string }>> } }).modelContext;
    return ((await ctx?.getTools()) ?? []).map(t => t.name).sort();
  })).toEqual(['find_roles', 'show_apply_pack', 'tailor_cv']);

test('page tools register on / and act on the direction screen', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'What work have you been doing?' })).toBeVisible();
  await expect(page.getByTestId('find-roles')).toBeVisible();
  await toolsReady(page);

  const found = await call(page, 'find_roles', { stateVersion: 0, description: DESCRIPTION });
  expect(found.error ?? null).toBeNull();
  expect(page.url()).toMatch(/\/$/);
  expect(page.url()).not.toMatch(/[?&#]all/);
  await expect(page.getByTestId('results')).toBeVisible();
  await expect(page.getByTestId('direction-sentence')).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Describe yourself' })).toHaveCount(0);

  const listing = page.locator('[data-move-kind="listing"]').first();
  await expect(listing).toBeVisible();
  const id = await listing.getAttribute('data-move-id');
  expect(id).toBeTruthy();
  expect(found.moves?.some(move => move.id === id && move.kind === 'listing')).toBe(true);

  const outline = await call(page, 'tailor_cv', { id: id! });
  expect(outline.error ?? null).toBeNull();
  expect(outline.roleId).toBe(id);
  await expect(page.getByTestId('cv-outline')).toContainText(outline.title ?? '');
  await expect(page.getByTestId('direction-sentence')).toBeVisible();

  const pack = await call(page, 'show_apply_pack', { id: id! });
  expect(pack.error ?? null).toBeNull();
  expect(pack.roleId).toBe(id);
  await expect(page.getByTestId('apply-pack')).toContainText(pack.title ?? '');
  await expect(page.getByTestId('results')).toBeVisible();
});
