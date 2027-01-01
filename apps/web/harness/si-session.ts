import { readFileSync } from 'node:fs';
import { createActor } from 'xstate';
import { readPool, type PublicPool } from '../../../packages/core/src/index.ts';
import { buildDirection } from '../src/direction-data.ts';
import {
  DESTINATION_KINDS,
  directionMachine,
  stateKeyOf,
  type DestinationKind,
  type DirectionEvent,
  type Move,
} from '../src/direction-machine.ts';
import { EMPTY_ABOUT_ME } from '../src/tracking-store.ts';

export type MachineName = 'direction';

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
  machine: MachineName = 'direction';
  pool: PublicPool | null = null;
  description = '';
  direction = createActor(directionMachine).start();
  dryRun = true;
  applied = false as const;
  sent = false as const;

  start(machine: MachineName = 'direction'): FlowStateView {
    this.machine = machine;
    this.description = '';
    this.direction.stop();
    this.direction = createActor(directionMachine).start();
    this.pool = loadPublicPool();
    return this.readState();
  }

  readState(): FlowStateView {
    const ds = this.direction.getSnapshot();
    const step = stateKeyOf(ds.value);
    return {
      machine: 'direction',
      step,
      version: ds.context.version,
      nextEvents: directionEventsOf(step),
      viewKind: step,
      confirming: step === 'awaitingApproval',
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
    const event = this.directionEvent(type, input);
    if (!event) return { error: `event ${type} is not allowed on direction`, refused: true, ...this.readState() };
    const before = this.direction.getSnapshot();
    if (!before.can(event)) return { error: `event ${type} refused in ${stateKeyOf(before.value)}`, refused: true, ...this.readState() };
    this.direction.send(event);
    return this.readState();
  }

  readPrepared(): Record<string, unknown> {
    return {
      ...this.readState(),
      dryRun: true,
      applied: false,
      sent: false,
    };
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
}

export const HARNESS_TOOLS = [
  {
    name: 'start_flow',
    title: 'Start flow',
    description: 'Load the public pool and start the direction machine.',
    inputSchema: { type: 'object', properties: { machine: { enum: ['direction'] } } },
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
    description: 'Send one event to the live machine. HE_APPROVES and HE_MOVED are person-only and always refused. Dry-run is the default.',
    inputSchema: {
      type: 'object',
      required: ['type'],
      properties: {
        type: { type: 'string' },
        id: { type: 'string' },
        kind: { type: 'string' },
        text: { type: 'string' },
      },
    },
  },
  {
    name: 'read_prepared_output',
    title: 'Read prepared output',
    description: 'Read the current prepared step. applied and sent stay false.',
    inputSchema: { type: 'object', properties: {} },
  },
] as const;

export const callHarnessTool = (session: SiSession, name: string, input: Record<string, unknown>): Record<string, unknown> => {
  switch (name) {
    case 'start_flow':
      return session.start('direction');
    case 'read_flow_state':
      return session.readState();
    case 'send_flow_event':
      return session.sendEvent(input);
    case 'read_prepared_output':
      return session.readPrepared();
    default:
      return { error: `unknown tool: ${name}` };
  }
};
