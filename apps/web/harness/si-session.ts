import { readFileSync } from 'node:fs';
import { createActor } from 'xstate';
import { gapGuidance } from '../../../packages/core/src/source-gaps.ts';
import { match, readPool, type MatchProfile, type MatchResult, type PublicPool } from '../../../packages/core/src/index.ts';
import { next, START, type FlowEvent, type Snap } from '../src/flow.ts';
import {
  buildApplyPack,
  buildCvOutline,
  confirmPending,
  needsPersonConfirm,
  parseFindRoles,
  parseRolePick,
  summarizeRoles,
} from '../src/page-tools.ts';
import { resultsMachine, type ResultsEvent } from '../src/results-machine.ts';
import { PAGE_TOOLS } from '../src/tool-catalog.ts';

export type MachineName = 'flow' | 'results';

export type FlowStateView = {
  machine: MachineName;
  step: string;
  version: number;
  nextEvents: string[];
  viewKind: string;
  confirming: boolean;
  dryRun: true;
  applied: false;
  sent: false;
};

const SAMPLE = new URL('../../../packages/core/fixtures/pool.sample.json', import.meta.url);

const loadPublicPool = (): PublicPool => {
  const parsed = readPool(JSON.parse(readFileSync(SAMPLE, 'utf8')));
  if (parsed.isErr()) throw new Error(`public pool rejected: ${parsed.error.kind}`);
  return parsed.value;
};

const flowEventsOf = (step: string): string[] => {
  const states = {
    loading: ['POOL_LOADED', 'POOL_FAILED'],
    failed: ['RETRY'],
    find: ['EDIT', 'MATCHED', 'MATCH_FAILED'],
    matched: ['EDIT', 'MATCHED', 'MATCH_FAILED', 'TAILOR', 'PACK', 'REQUEST_CONFIRM'],
    tailored: ['EDIT', 'MATCHED', 'MATCH_FAILED', 'TAILOR', 'PACK', 'REQUEST_CONFIRM'],
    pack: ['EDIT', 'MATCHED', 'MATCH_FAILED', 'TAILOR', 'PACK', 'REQUEST_CONFIRM'],
    destinationOpen: ['EDIT', 'MATCHED', 'MATCH_FAILED', 'TAILOR', 'PACK', 'REQUEST_CONFIRM'],
    confirming: ['REQUEST_CONFIRM', 'CONFIRM', 'CANCEL', 'CONFIRM_FAILED'],
  } as const;
  return [...(states[step as keyof typeof states] ?? [])];
};

const resultsEventsOf = (step: string): string[] => {
  const states = {
    ask: ['MATCHED'],
    results: ['OPEN_ROLE', 'OPEN_FILTERS', 'SHOW_MORE', 'EDIT', 'MATCHED'],
    detail: ['CLOSE', 'OPEN_ROLE', 'EDIT'],
    filters: ['CLOSE', 'EDIT', 'MATCHED'],
  } as const;
  return [...(states[step as keyof typeof states] ?? [])];
};

export class SiSession {
  machine: MachineName = 'flow';
  snap: Snap = START;
  pool: PublicPool | null = null;
  description = '';
  goal = '';
  lastAsk: { ask: MatchProfile; pool: PublicPool } | null = null;
  lastResult: MatchResult | null = null;
  results = createActor(resultsMachine).start();
  dryRun = true;
  applied = false as const;
  sent = false as const;

  start(machine: MachineName = 'flow'): FlowStateView {
    this.machine = machine;
    this.snap = START;
    this.description = '';
    this.goal = '';
    this.lastAsk = null;
    this.lastResult = null;
    this.results.stop();
    this.results = createActor(resultsMachine).start();
    this.pool = loadPublicPool();
    const loaded = next(this.snap, { type: 'POOL_LOADED' });
    if (!loaded) throw new Error('POOL_LOADED refused');
    this.snap = loaded;
    return this.readState();
  }

  readState(): FlowStateView {
    if (this.machine === 'results') {
      const step = String(this.results.getSnapshot().value);
      return {
        machine: 'results',
        step,
        version: this.snap.version,
        nextEvents: resultsEventsOf(step),
        viewKind: this.snap.view.kind,
        confirming: false,
        dryRun: true,
        applied: false,
        sent: false,
      };
    }
    return {
      machine: 'flow',
      step: this.snap.step,
      version: this.snap.version,
      nextEvents: flowEventsOf(this.snap.step),
      viewKind: this.snap.view.kind,
      confirming: this.snap.step === 'confirming',
      dryRun: true,
      applied: false,
      sent: false,
    };
  }

  sendEvent(input: Record<string, unknown>): Record<string, unknown> {
    const type = input['type'];
    if (typeof type !== 'string' || type.length === 0) return { error: 'type is required', ...this.readState() };
    if (this.machine === 'results') {
      const event = type === 'OPEN_ROLE' && typeof input['id'] === 'string'
        ? { type: 'OPEN_ROLE' as const, id: input['id'] }
        : { type } as ResultsEvent;
      const before = this.results.getSnapshot();
      this.results.send(event);
      const after = this.results.getSnapshot();
      if (before.value === after.value && before.context === after.context && type !== 'SHOW_MORE' && type !== 'MATCHED' && type !== 'OPEN_ROLE') {
        return { error: `event ${type} refused`, ...this.readState() };
      }
      return this.readState();
    }
    if (type === 'CONFIRM') {
      const approval = input['approval'];
      if (typeof approval !== 'string' || approval.trim().length === 0) {
        return { error: 'CONFIRM needs a separate approval. Apply stays behind explicit consent.', refused: true, ...this.readPrepared() };
      }
      if (this.snap.step !== 'confirming') return { error: 'CONFIRM is taken only from confirming', ...this.readState() };
      const confirmed = next(this.snap, { type: 'CONFIRM' });
      if (!confirmed) return { error: 'CONFIRM refused', ...this.readState() };
      this.snap = confirmed;
      return { ...this.readPrepared(), confirmed: true, dryRun: true, applied: false, sent: false, notice: 'Dry-run only. The public build never applies or sends.' };
    }
    const event = this.flowEvent(type, input);
    if (!event) return { error: `event ${type} is not a flow event`, ...this.readState() };
    const taken = next(this.snap, event);
    if (!taken) return { error: `event ${type} refused in ${this.snap.step}`, ...this.readState() };
    this.snap = taken;
    return this.readState();
  }

  readPrepared(): Record<string, unknown> {
    return {
      ...this.readState(),
      outline: this.snap.outline,
      pack: this.snap.pack,
      ask: this.snap.ask,
      dryRun: true,
      applied: false,
      sent: false,
    };
  }

  findRoles(input: Record<string, unknown>): Record<string, unknown> {
    const parsed = parseFindRoles(input);
    if (!parsed.ok) return { error: parsed.error, stateVersion: this.snap.version };
    if (this.snap.step === 'confirming') return summarizeRoles({ ...confirmPending(this.snap.version), result: null, verdict: 'refused' });
    if (parsed.value.baseVersion !== this.snap.version) {
      return summarizeRoles({ stateVersion: this.snap.version, result: null, verdict: 'refused', error: `StaleWrite: base ${parsed.value.baseVersion}, current ${this.snap.version}` });
    }
    if (!this.pool) return { error: 'pool not loaded', stateVersion: this.snap.version };
    if (parsed.value.change.description !== undefined) this.description = parsed.value.change.description;
    if (parsed.value.change.goal !== undefined) this.goal = parsed.value.change.goal;
    const ask: MatchProfile = {
      description: this.description,
      goal: this.goal,
      region: parsed.value.change.regions ?? [],
      remote: parsed.value.change.remote ?? 'any',
      productOnly: parsed.value.change.productOnly === true,
    };
    const result = match(ask, this.pool);
    this.lastAsk = { ask, pool: this.pool };
    if (result.isOk()) {
      this.lastResult = result.value;
      const taken = next(this.snap, { type: 'MATCHED', view: { kind: 'results', result: result.value, ms: 1 } });
      if (taken) this.snap = taken;
      if (this.machine === 'results') this.results.send({ type: 'MATCHED' });
      const gap = gapGuidance(ask, this.pool, result.value);
      return { ...summarizeRoles({ stateVersion: this.snap.version, result: result.value, verdict: 'results', error: null }), gap };
    }
    this.lastResult = null;
    const view = result.error.kind === 'ZeroResults'
      ? { kind: 'zeroResults' as const, widen: result.error.widen }
      : result.error.kind === 'OutOfScope'
        ? { kind: 'outOfScope' as const, reason: result.error.reason }
        : result.error.kind === 'PiiDetected'
          ? { kind: 'piiWarning' as const, kinds: [...new Set(result.error.spans.map(span => span.pii))] }
          : { kind: 'inputError' as const, msg: result.error.kind };
    const taken = next(this.snap, { type: 'MATCH_FAILED', view });
    if (taken) this.snap = taken;
    const gap = gapGuidance(ask, this.pool, null);
    return { ...summarizeRoles({ stateVersion: this.snap.version, result: null, verdict: result.error.kind, error: result.error.kind }), gap };
  }

  tailorCv(input: Record<string, unknown>): Record<string, unknown> {
    const parsed = parseRolePick(input);
    if (!parsed.ok) return { error: parsed.error, stateVersion: this.snap.version };
    if (this.snap.step === 'confirming') return confirmPending(this.snap.version);
    const row = this.rowOf(parsed.value.id);
    if (!row) return { error: 'not a role shown on the page', stateVersion: this.snap.version };
    const outline = buildCvOutline(this.description, row);
    const taken = next(this.snap, { type: 'TAILOR', outline });
    if (!taken) return { error: 'TAILOR refused', stateVersion: this.snap.version };
    this.snap = taken;
    return { stateVersion: this.snap.version, ...outline };
  }

  showApplyPack(input: Record<string, unknown>): Record<string, unknown> {
    const parsed = parseRolePick(input);
    if (!parsed.ok) return { error: parsed.error, stateVersion: this.snap.version };
    if (needsPersonConfirm(parsed.value)) return this.requestApply(parsed.value.id);
    if (this.snap.step === 'confirming') return confirmPending(this.snap.version);
    const row = this.rowOf(parsed.value.id);
    if (!row) return { error: 'not a role shown on the page', stateVersion: this.snap.version };
    const pack = buildApplyPack(row);
    const taken = next(this.snap, { type: 'PACK', pack });
    if (!taken) return { error: 'PACK refused', stateVersion: this.snap.version };
    this.snap = taken;
    return { stateVersion: this.snap.version, ...pack, dryRun: true, applied: false, sent: false };
  }

  requestApply(id: string): Record<string, unknown> {
    const row = this.rowOf(id);
    if (!row) return { error: 'not a role shown on the page', stateVersion: this.snap.version };
    const pack = buildApplyPack(row);
    const taken = next(this.snap, {
      type: 'REQUEST_CONFIRM',
      ask: {
        id: this.snap.version + 1,
        title: `Open the posting for ${row.title}?`,
        body: `${row.title} at ${row.company}${row.location ? `, ${row.location}` : ''}. You apply on the employer's page.`,
        pack,
      },
    });
    if (!taken) return { error: 'REQUEST_CONFIRM refused', stateVersion: this.snap.version, applied: false, sent: false };
    this.snap = taken;
    return {
      stateVersion: this.snap.version,
      needsConsent: true,
      dryRun: true,
      applied: false,
      sent: false,
      error: 'Apply needs a separate CONFIRM event with an approval. Dry-run is the default.',
      pack,
    };
  }

  private rowOf(id: string) {
    const view = this.snap.view;
    return view.kind === 'results' ? (Object.values(view.result.groups).flat().find(row => row.id === id) ?? null) : null;
  }

  private flowEvent(type: string, input: Record<string, unknown>): FlowEvent | null {
    switch (type) {
      case 'POOL_LOADED':
      case 'POOL_FAILED':
      case 'RETRY':
      case 'EDIT':
      case 'CANCEL':
      case 'CONFIRM_FAILED':
        return { type };
      case 'MATCHED':
        if (this.lastResult) return { type, view: { kind: 'results', result: this.lastResult, ms: 1 } };
        return null;
      case 'MATCH_FAILED':
        return { type, view: { kind: 'outOfScope', reason: typeof input['reason'] === 'string' ? input['reason'] : 'refused' } };
      case 'TAILOR':
        return this.snap.outline ? { type, outline: this.snap.outline } : null;
      case 'PACK':
        return this.snap.pack ? { type, pack: this.snap.pack } : null;
      case 'REQUEST_CONFIRM':
        return this.snap.pack ? { type, ask: { id: this.snap.version + 1, title: 'Person confirm needed', body: 'Apply stays behind consent.', pack: this.snap.pack } } : null;
      default:
        return null;
    }
  }
}

export const HARNESS_TOOLS = [
  {
    name: 'start_flow',
    title: 'Start flow',
    description: 'Load the public pool and start the web flow or results machine.',
    inputSchema: { type: 'object', properties: { machine: { enum: ['flow', 'results'] } } },
  },
  {
    name: 'read_flow_state',
    title: 'Read flow state',
    description: 'Read the current step, version, and the next events the machine will take.',
    inputSchema: { type: 'object', properties: {} },
  },
  {
    name: 'send_flow_event',
    title: 'Send flow event',
    description: 'Send one event to the live machine. CONFIRM needs a separate approval. Dry-run is the default.',
    inputSchema: {
      type: 'object',
      required: ['type'],
      properties: {
        type: { type: 'string' },
        id: { type: 'string' },
        approval: { type: 'string', description: 'Required for CONFIRM. A real apply still stays a dry-run on the public build.' },
      },
    },
  },
  {
    name: 'read_prepared_output',
    title: 'Read prepared output',
    description: 'Read the prepared CV outline and apply pack. applied and sent stay false.',
    inputSchema: { type: 'object', properties: {} },
  },
  ...PAGE_TOOLS,
] as const;

export const callHarnessTool = (session: SiSession, name: string, input: Record<string, unknown>): Record<string, unknown> => {
  switch (name) {
    case 'start_flow':
      return session.start(input['machine'] === 'results' ? 'results' : 'flow');
    case 'read_flow_state':
      return session.readState();
    case 'send_flow_event':
      return session.sendEvent(input);
    case 'read_prepared_output':
      return session.readPrepared();
    case 'find_roles':
      return session.findRoles(input);
    case 'tailor_cv':
      return session.tailorCv(input);
    case 'show_apply_pack':
      return session.showApplyPack(input);
    default:
      return { error: `unknown tool: ${name}` };
  }
};
