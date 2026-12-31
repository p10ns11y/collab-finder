import { readFileSync } from 'node:fs';
import { createActor } from 'xstate';
import { gapGuidance } from '../../../packages/core/src/source-gaps.ts';
import { match, readPool, type MatchProfile, type MatchResult, type PublicPool } from '../../../packages/core/src/index.ts';
import { buildDirection } from '../src/direction-data.ts';
import {
  DESTINATION_KINDS,
  directionMachine,
  stateKeyOf,
  type DestinationKind,
  type DirectionEvent,
  type Move,
} from '../src/direction-machine.ts';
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
import { EMPTY_ABOUT_ME } from '../src/tracking-store.ts';

export type MachineName = 'flow' | 'results' | 'direction';

export const PERSON_ONLY_EVENTS = ['HE_APPROVES', 'HE_MOVED'] as const;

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
    postingOpened: ['EDIT', 'MATCHED', 'MATCH_FAILED', 'TAILOR', 'PACK', 'REQUEST_CONFIRM'],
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

const directionEventsOf = (step: string): string[] => {
  if (step.startsWith('destinationOpen')) return ['PREPARE', 'BACK'];
  const states = {
    ask: ['DESCRIBE'],
    pointing: ['POINTED'],
    results: ['PICK', 'SHOW_TYPE', 'EDIT'],
    alternatives: ['PICK', 'SHOW_TYPE', 'EDIT'],
    screening: ['SCREEN_PASS', 'SCREEN_HIDE', 'SCREEN_FLAG'],
    flagged: ['HE_KEEPS', 'HE_DROPS'],
    researching: ['RESEARCHED'],
    packDraft: ['DRAFTED'],
    packPreview: ['HE_EDITS', 'HE_REVIEWS'],
    awaitingApproval: ['HE_CHANGES', 'HE_SKIPS'],
    approved: ['HE_CHANGES'],
    moved: ['CONFIRMATION_SEEN', 'NO_CONFIRMATION'],
    needsCheck: ['HE_CONFIRMS'],
    watching: ['DECLINE_SEEN', 'NEXT_STAGE_SEEN', 'NO_REPLY'],
    waiting: ['DECLINE_SEEN', 'NEXT_STAGE_SEEN'],
    declined: ['FEEDBACK_RECORDED'],
    dropped: ['BACK'],
  } as const;
  return [...(states[step as keyof typeof states] ?? [])];
};

const isDestinationKind = (v: unknown): v is DestinationKind =>
  typeof v === 'string' && (DESTINATION_KINDS as ReadonlyArray<string>).includes(v);

export class SiSession {
  machine: MachineName = 'flow';
  snap: Snap = START;
  pool: PublicPool | null = null;
  description = '';
  goal = '';
  lastAsk: { ask: MatchProfile; pool: PublicPool } | null = null;
  lastResult: MatchResult | null = null;
  results = createActor(resultsMachine).start();
  direction = createActor(directionMachine).start();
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
    this.direction.stop();
    this.direction = createActor(directionMachine).start();
    this.pool = loadPublicPool();
    const loaded = next(this.snap, { type: 'POOL_LOADED' });
    if (!loaded) throw new Error('POOL_LOADED refused');
    this.snap = loaded;
    return this.readState();
  }

  readState(): FlowStateView {
    if (this.machine === 'direction') {
      const ds = this.direction.getSnapshot();
      const step = stateKeyOf(ds.value);
      return {
        machine: 'direction',
        step,
        version: ds.context.version,
        nextEvents: directionEventsOf(step),
        viewKind: this.snap.view.kind,
        confirming: step === 'awaitingApproval',
        dryRun: true,
        applied: false,
        sent: false,
      };
    }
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
    if ((PERSON_ONLY_EVENTS as ReadonlyArray<string>).includes(type)) {
      return {
        error: `${type} is person-only. Harness tools can propose and ask for approval, never grant it.`,
        refused: true,
        ...this.readState(),
      };
    }
    if (this.machine === 'direction') {
      const event = this.directionEvent(type, input);
      if (!event) return { error: `event ${type} is not allowed on direction`, refused: true, ...this.readState() };
      const before = this.direction.getSnapshot();
      if (!before.can(event)) return { error: `event ${type} refused in ${stateKeyOf(before.value)}`, refused: true, ...this.readState() };
      this.direction.send(event);
      return this.readState();
    }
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

  private directionEvent(type: string, input: Record<string, unknown>): DirectionEvent | null {
    switch (type) {
      case 'DESCRIBE': {
        const text = typeof input['text'] === 'string' && input['text'].trim().length > 0
          ? input['text']
          : (this.description || 'Senior backend engineer, Go and Postgres, distributed systems');
        this.description = text;
        return { type: 'DESCRIBE', text };
      }
      case 'POINTED': {
        if (Array.isArray(input['moves'])) {
          const moves = input['moves'] as ReadonlyArray<Move>;
          const destinations = typeof input['destinations'] === 'number' ? input['destinations'] : moves.length;
          const marketUsable = typeof input['marketUsable'] === 'boolean' ? input['marketUsable'] : destinations > 0;
          return { type: 'POINTED', destinations, marketUsable, moves };
        }
        if (!this.pool) return null;
        const built = buildDirection({
          description: this.description || 'Senior backend engineer, Go and Postgres, distributed systems',
          pool: this.pool,
          aboutMe: EMPTY_ABOUT_ME,
          trackedMoves: [],
          keptIds: new Set(),
          droppedIds: new Set(),
        });
        return {
          type: 'POINTED',
          destinations: built.activeMoves.length,
          marketUsable: built.marketUsable,
          moves: [...built.activeMoves, ...built.flaggedMoves],
        };
      }
      case 'PICK': {
        const ds = this.direction.getSnapshot();
        const id = typeof input['id'] === 'string' ? input['id'] : ds.context.moves[0]?.id;
        const hit = ds.context.moves.find(m => m.id === id);
        const kind = isDestinationKind(input['kind']) ? input['kind'] : hit?.kind;
        return id && kind ? { type: 'PICK', id, kind } : null;
      }
      case 'SHOW_TYPE': {
        const k = input['kind'];
        return k === 'all' || isDestinationKind(k) ? { type: 'SHOW_TYPE', kind: k } : null;
      }
      case 'SCREEN_HIDE':
        return { type: 'SCREEN_HIDE', reason: typeof input['reason'] === 'string' ? input['reason'] : 'screened' };
      case 'SCREEN_FLAG':
        return { type: 'SCREEN_FLAG', reason: typeof input['reason'] === 'string' ? input['reason'] : 'flagged' };
      case 'RESEARCHED':
        return { type: 'RESEARCHED', unchecked: Array.isArray(input['unchecked']) ? input['unchecked'].filter((x): x is string => typeof x === 'string') : [] };
      case 'SCREEN_PASS':
      case 'HE_KEEPS':
      case 'HE_DROPS':
      case 'PREPARE':
      case 'DRAFTED':
      case 'HE_EDITS':
      case 'HE_REVIEWS':
      case 'HE_CHANGES':
      case 'HE_SKIPS':
      case 'CONFIRMATION_SEEN':
      case 'NO_CONFIRMATION':
      case 'HE_CONFIRMS':
      case 'DECLINE_SEEN':
      case 'NEXT_STAGE_SEEN':
      case 'NO_REPLY':
      case 'FEEDBACK_RECORDED':
      case 'BACK':
      case 'EDIT':
        return { type };
      default:
        return null;
    }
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
    description: 'Load the public pool and start the web flow, results, or direction machine.',
    inputSchema: { type: 'object', properties: { machine: { enum: ['flow', 'results', 'direction'] } } },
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
    description: 'Send one event to the live machine. HE_APPROVES and HE_MOVED are person-only and always refused; CONFIRM needs a separate approval. Dry-run is the default.',
    inputSchema: {
      type: 'object',
      required: ['type'],
      properties: {
        type: { type: 'string' },
        id: { type: 'string' },
        kind: { type: 'string' },
        text: { type: 'string' },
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
    case 'start_flow': {
      const m = input['machine'];
      return session.start(m === 'results' || m === 'direction' ? m : 'flow');
    }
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
