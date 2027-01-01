import type {} from 'webmcp-types';
import type { MatchRow } from '../../../packages/core/src/index.ts';
import {
  buildApplyPack,
  buildCvOutline,
  confirmedButNotSent,
  confirmPending,
  confirmUnavailable,
  declinedConfirm,
  needsPersonConfirm,
  panelUnavailable,
  parseFindRoles,
  parseRolePick,
  type ApplyPack,
  type CvOutline,
  type FindRolesChange,
} from './page-tools.ts';
import { pageTool } from './tool-catalog.ts';

export type AgentSearch = FindRolesChange;
export type DirectionToolMove = { id: string; title: string; company: string; kind: string };
export type HostAnswer = { stateVersion: number; moves: ReadonlyArray<DirectionToolMove>; error: string | null; note?: string };
export type WebMcpHost = {
  version(): number;
  search(change: AgentSearch): HostAnswer;
  description(): string;
  rowOf(id: string): MatchRow | null;
  pending(): boolean;
  confirmApplyOrSend(ask: { title: string; body: string; pack: ApplyPack }): Promise<ConfirmOutcome>;
  showCvOutline(outline: CvOutline): Promise<boolean>;
  showApplyPack(pack: ApplyPack): Promise<boolean>;
};

export type ConfirmOutcome = 'confirmed' | 'cancelled' | 'unavailable' | 'unshown';

type AnyContext = { registerTool(tool: object, options?: { signal?: AbortSignal }): Promise<void> };

export const modelContext = (): AnyContext | null => {
  const doc = globalThis.document?.modelContext;
  if (doc && typeof doc.registerTool === 'function') return doc;
  const nav = (globalThis.navigator as unknown as { modelContext?: AnyContext | undefined } | undefined)?.modelContext;
  return nav && typeof nav.registerTool === 'function' ? nav : null;
};

const afterFirstPaint = (signal: AbortSignal): Promise<boolean> => new Promise(resolve => {
  if (signal.aborted) { resolve(false); return; }
  let idleId: number | undefined;
  let idleTimeoutId: ReturnType<typeof setTimeout> | undefined;
  let paintTimeoutId: ReturnType<typeof setTimeout> | undefined;
  let settled = false;
  let idleArmed = false;
  const finish = (ok: boolean) => {
    if (settled) return;
    settled = true;
    signal.removeEventListener('abort', onAbort);
    if (idleId !== undefined && typeof cancelIdleCallback === 'function') cancelIdleCallback(idleId);
    if (idleTimeoutId !== undefined) clearTimeout(idleTimeoutId);
    if (paintTimeoutId !== undefined) clearTimeout(paintTimeoutId);
    resolve(ok);
  };
  const onAbort = () => finish(false);
  const armIdle = () => {
    if (idleArmed || settled) return;
    idleArmed = true;
    if (signal.aborted) { finish(false); return; }
    if (typeof requestIdleCallback === 'function') idleId = requestIdleCallback(() => finish(true));
    else idleTimeoutId = setTimeout(() => finish(true), 0);
  };
  signal.addEventListener('abort', onAbort, { once: true });
  requestAnimationFrame(() => {
    if (signal.aborted) { finish(false); return; }
    requestAnimationFrame(armIdle);
  });
  paintTimeoutId = setTimeout(armIdle, 1500);
});

let polyfill: Promise<void> | undefined;

export async function ensureWebMcp(signal: AbortSignal): Promise<AnyContext | null> {
  const current = modelContext();
  if (current) return current;
  if (!await afterFirstPaint(signal)) return null;
  const again = modelContext();
  if (again) return again;
  polyfill ??= import('@w3c/webmcp-polyfill').then(mod => { if (!modelContext()) mod.installWebMCP(); });
  try { await polyfill; }
  catch { polyfill = undefined; return null; }
  if (signal.aborted) return null;
  return modelContext();
}

export async function registerWebMcp(app: WebMcpHost, signal: AbortSignal): Promise<void> {
  const mc = await ensureWebMcp(signal);
  if (!mc || signal.aborted) return;
  const opts = { signal };
  const afterConfirm = async (id: string) => {
    const row = app.rowOf(id);
    if (!row) return { stateVersion: app.version(), error: 'not a role shown on the page' };
    const pack = buildApplyPack(row);
    const outcome = await app.confirmApplyOrSend({
      title: `Open the posting for ${row.title}?`,
      body: `${row.title} at ${row.company}${row.location ? `, ${row.location}` : ''}. You apply on the employer's page.`,
      pack,
    });
    if (outcome === 'cancelled') return declinedConfirm(app.version());
    if (outcome === 'unshown') return { ...panelUnavailable(app.version(), 'apply pack'), applied: false, sent: false };
    if (outcome !== 'confirmed') return confirmUnavailable(app.version());
    return { ...confirmedButNotSent(app.version(), row.url), pack };
  };
  const ignoreAbort = (err: unknown) => {
    if (signal.aborted || (err instanceof DOMException && err.name === 'AbortError')) return;
    throw err;
  };
  try {
    await Promise.all([
      mc.registerTool({
        ...pageTool('find_roles'),
        execute: (input: Record<string, unknown>) => {
          const parsed = parseFindRoles(input);
          if (!parsed.ok) return { error: parsed.error, stateVersion: app.version(), moves: [] };
          if (app.pending()) return { ...confirmPending(app.version()), moves: [] };
          const base = parsed.value.baseVersion;
          const v = app.version();
          if (base !== v) return { stateVersion: v, moves: [], error: `StaleWrite: base ${base}, current ${v}` };
          return app.search(parsed.value.change);
        },
      }, opts),
      mc.registerTool({
        ...pageTool('tailor_cv'),
        execute: async (input: Record<string, unknown>) => {
          const parsed = parseRolePick(input);
          if (!parsed.ok) return { error: parsed.error, stateVersion: app.version() };
          if (app.pending()) return confirmPending(app.version());
          const row = app.rowOf(parsed.value.id);
          if (!row) return { error: 'not a role shown on the page', stateVersion: app.version() };
          const outline = buildCvOutline(app.description(), row);
          if (!await app.showCvOutline(outline)) return panelUnavailable(app.version(), 'CV outline');
          return { stateVersion: app.version(), ...outline };
        },
      }, opts),
      mc.registerTool({
        ...pageTool('show_apply_pack'),
        execute: async (input: Record<string, unknown>) => {
          const parsed = parseRolePick(input);
          if (!parsed.ok) return { error: parsed.error, stateVersion: app.version() };
          if (needsPersonConfirm(parsed.value)) return afterConfirm(parsed.value.id);
          if (app.pending()) return confirmPending(app.version());
          const row = app.rowOf(parsed.value.id);
          if (!row) return { error: 'not a role shown on the page', stateVersion: app.version() };
          const pack = buildApplyPack(row);
          if (!await app.showApplyPack(pack)) return panelUnavailable(app.version(), 'apply pack');
          return { stateVersion: app.version(), ...pack };
        },
      }, opts),
    ].map(task => Promise.resolve(task).catch(ignoreAbort)));
  } catch (err) {
    ignoreAbort(err);
  }
}
