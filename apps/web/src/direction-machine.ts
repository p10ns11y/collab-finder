import { assign, setup, type StateValue } from 'xstate';

export type DestinationKind = 'listing' | 'project' | 'collaboration' | 'study' | 'person' | 'skill';

export const DESTINATION_KINDS: ReadonlyArray<DestinationKind> = [
  'listing',
  'project',
  'collaboration',
  'study',
  'person',
  'skill',
];

type MoveBase = {
  id: string;
  title: string;
  source: string;
  postedAt: string | null;
  checkedAt: string;
  reason: string;
};

export type Move =
  | (MoveBase & { kind: 'listing'; organisation: string; url: string })
  | (MoveBase & { kind: 'project'; organisation: string | null; url: string | null })
  | (MoveBase & { kind: 'collaboration'; organisation: string | null; url: string | null })
  | (MoveBase & { kind: 'study'; provider: string | null; url: string | null })
  | (MoveBase & { kind: 'person'; publicProfileUrl: string | null })
  | (MoveBase & { kind: 'skill'; resources: ReadonlyArray<string> });

export type MoveRecord = 'personWord' | 'destinationConfirmation';

export type DirectionEvent =
  | { type: 'DESCRIBE'; text: string }
  | { type: 'POINTED'; destinations: number; marketUsable: boolean; moves?: ReadonlyArray<Move> }
  | { type: 'PICK'; id: string; kind: DestinationKind }
  | { type: 'SCREEN_PASS' }
  | { type: 'SCREEN_HIDE'; reason: string }
  | { type: 'SCREEN_FLAG'; reason: string }
  | { type: 'HE_KEEPS' }
  | { type: 'HE_DROPS' }
  | { type: 'PREPARE' }
  | { type: 'RESEARCHED'; unchecked: ReadonlyArray<string> }
  | { type: 'DRAFTED' }
  | { type: 'HE_EDITS' }
  | { type: 'HE_REVIEWS' }
  | { type: 'HE_APPROVES' }
  | { type: 'HE_CHANGES' }
  | { type: 'HE_SKIPS' }
  | { type: 'HE_MOVED'; record: MoveRecord }
  | { type: 'CONFIRMATION_SEEN' }
  | { type: 'NO_CONFIRMATION' }
  | { type: 'HE_CONFIRMS' }
  | { type: 'DECLINE_SEEN' }
  | { type: 'NEXT_STAGE_SEEN' }
  | { type: 'NO_REPLY' }
  | { type: 'FEEDBACK_RECORDED' }
  | { type: 'BACK' }
  | { type: 'SHOW_TYPE'; kind: DestinationKind | 'all' }
  | { type: 'EDIT' };

export type DirectionContext = {
  kind: DestinationKind | null;
  id: string | null;
  version: number;
  approvedVersion: number | null;
  record: MoveRecord | null;
  unchecked: ReadonlyArray<string>;
  moves: ReadonlyArray<Move>;
  shown: DestinationKind | 'all';
};

export const directionMachine = setup({
  types: { context: {} as DirectionContext, events: {} as DirectionEvent },
  guards: {
    shownTypeHasMoves: ({ context, event }) => {
      if (event.type !== 'SHOW_TYPE') return false;
      return context.moves.some(m => event.kind === 'all' || m.kind === event.kind);
    },
    hasDestinations: ({ event }) => event.type === 'POINTED' && event.destinations > 0 && event.marketUsable,
    recordedByPersonOrDestination: ({ event }) =>
      event.type === 'HE_MOVED' && (event.record === 'personWord' || event.record === 'destinationConfirmation'),
    isListing: ({ context }) => context.kind === 'listing',
    isProject: ({ context }) => context.kind === 'project',
    isCollaboration: ({ context }) => context.kind === 'collaboration',
    isStudy: ({ context }) => context.kind === 'study',
    isPerson: ({ context }) => context.kind === 'person',
    isSkill: ({ context }) => context.kind === 'skill',
    approvalStillCurrent: ({ context }) => context.approvedVersion !== null && context.approvedVersion === context.version,
  },
  actions: {
    storeMoves: assign(({ event }) => (event.type === 'POINTED' ? { moves: event.moves ?? [], shown: 'all' as const } : {})),
    showType: assign(({ event }) => (event.type === 'SHOW_TYPE' ? { shown: event.kind } : {})),
    pick: assign(({ event }) => (event.type === 'PICK' ? { id: event.id, kind: event.kind, approvedVersion: null, record: null, unchecked: [] } : {})),
    noteUnchecked: assign(({ event }) => (event.type === 'RESEARCHED' ? { unchecked: event.unchecked } : {})),
    approve: assign(({ context }) => ({ approvedVersion: context.version })),
    edited: assign(({ context }) => ({ version: context.version + 1, approvedVersion: null })),
    recordMove: assign(({ event }) => (event.type === 'HE_MOVED' ? { record: event.record } : {})),
  },
}).createMachine({
  id: 'direction',
  initial: 'ask',
  context: {
    kind: null,
    id: null,
    version: 0,
    approvedVersion: null,
    record: null,
    unchecked: [],
    moves: [],
    shown: 'all',
  },
  states: {
    ask: { on: { DESCRIBE: 'pointing' } },
    pointing: {
      on: {
        POINTED: [
          { target: 'results', guard: 'hasDestinations', actions: 'storeMoves' },
          { target: 'alternatives', actions: 'storeMoves' },
        ],
      },
    },
    alternatives: {
      on: {
        PICK: { target: 'screening', actions: 'pick' },
        SHOW_TYPE: [
          { target: 'results', guard: 'shownTypeHasMoves', actions: 'showType' },
          { target: 'alternatives', actions: 'showType' },
        ],
        EDIT: 'ask',
      },
    },
    results: {
      on: {
        PICK: { target: 'screening', actions: 'pick' },
        SHOW_TYPE: [
          { target: 'results', guard: 'shownTypeHasMoves', actions: 'showType' },
          { target: 'alternatives', actions: 'showType' },
        ],
        EDIT: 'ask',
      },
    },
    screening: {
      on: {
        SCREEN_PASS: [
          { target: 'destinationOpen.listing', guard: 'isListing' },
          { target: 'destinationOpen.project', guard: 'isProject' },
          { target: 'destinationOpen.collaboration', guard: 'isCollaboration' },
          { target: 'destinationOpen.study', guard: 'isStudy' },
          { target: 'destinationOpen.person', guard: 'isPerson' },
          { target: 'destinationOpen.skill', guard: 'isSkill' },
        ],
        SCREEN_HIDE: 'flagged',
        SCREEN_FLAG: 'flagged',
      },
    },
    flagged: {
      on: {
        HE_KEEPS: [
          { target: 'destinationOpen.listing', guard: 'isListing' },
          { target: 'destinationOpen.project', guard: 'isProject' },
          { target: 'destinationOpen.collaboration', guard: 'isCollaboration' },
          { target: 'destinationOpen.study', guard: 'isStudy' },
          { target: 'destinationOpen.person', guard: 'isPerson' },
          { target: 'destinationOpen.skill', guard: 'isSkill' },
        ],
        HE_DROPS: 'results',
      },
    },
    destinationOpen: {
      initial: 'listing',
      states: {
        listing: {},
        project: {},
        collaboration: {},
        study: {},
        person: {},
        skill: {},
      },
      on: { PREPARE: 'researching', BACK: 'results' },
    },
    researching: { on: { RESEARCHED: { target: 'packDraft', actions: 'noteUnchecked' } } },
    packDraft: { on: { DRAFTED: 'packPreview' } },
    packPreview: {
      on: {
        HE_EDITS: { target: 'packDraft', actions: 'edited' },
        HE_REVIEWS: 'awaitingApproval',
        BACK: 'results',
      },
    },
    awaitingApproval: {
      on: {
        HE_APPROVES: { target: 'approved', actions: 'approve' },
        HE_CHANGES: { target: 'packPreview', actions: 'edited' },
        HE_SKIPS: 'dropped',
      },
    },
    approved: {
      on: {
        HE_MOVED: { target: 'moved', guard: 'recordedByPersonOrDestination', actions: 'recordMove' },
        HE_CHANGES: { target: 'packPreview', actions: 'edited' },
      },
    },
    moved: {
      on: {
        CONFIRMATION_SEEN: 'watching',
        NO_CONFIRMATION: 'needsCheck',
      },
    },
    needsCheck: { on: { HE_CONFIRMS: 'watching' } },
    watching: {
      on: {
        DECLINE_SEEN: 'declined',
        NEXT_STAGE_SEEN: 'nextStage',
        NO_REPLY: 'waiting',
      },
    },
    declined: { on: { FEEDBACK_RECORDED: 'captured' } },
    nextStage: {},
    waiting: {
      on: {
        DECLINE_SEEN: 'declined',
        NEXT_STAGE_SEEN: 'nextStage',
      },
    },
    captured: {},
    dropped: { on: { BACK: 'results' } },
  },
});

export function serializeDirectionState(value: StateValue): string {
  if (typeof value === 'string') return value;
  const entries = Object.entries(value);
  return entries.map(([k, v]) => `${k}.${serializeDirectionState(v as StateValue)}`).join(',');
}

export type StageKey = 'prepare' | 'find' | 'tailor' | 'review' | 'move' | 'track';

export const STAGE_LABELS: ReadonlyArray<{ key: StageKey; label: string }> = [
  { key: 'prepare', label: 'Prepare' },
  { key: 'find', label: 'Find' },
  { key: 'tailor', label: 'Tailor' },
  { key: 'review', label: 'Review' },
  { key: 'move', label: 'Move' },
  { key: 'track', label: 'Track' },
];

export function stageOfState(state: string): StageKey {
  if (state === 'ask' || state === 'pointing') return 'prepare';
  if (state === 'results' || state === 'alternatives' || state === 'screening' || state === 'flagged' || state === 'dropped') return 'find';
  if (state.startsWith('destinationOpen') || state === 'researching' || state === 'packDraft' || state === 'packPreview') return 'tailor';
  if (state === 'awaitingApproval') return 'review';
  if (state === 'approved') return 'move';
  return 'track';
}
