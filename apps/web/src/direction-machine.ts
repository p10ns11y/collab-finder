import { assertEvent, assign, setup } from 'xstate';

export type ListingKind = 'listing';
export type ProjectKind = 'project';
export type CollaborationKind = 'collaboration';
export type StudyKind = 'study';
export type PersonKind = 'person';
export type SkillKind = 'skill';

export type DestinationKind =
  | ListingKind
  | ProjectKind
  | CollaborationKind
  | StudyKind
  | PersonKind
  | SkillKind;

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

export type ListingMove = MoveBase & { kind: ListingKind; organisation: string; url: string };
export type ProjectMove = MoveBase & { kind: ProjectKind; organisation: string | null; url: string | null };
export type CollaborationMove = MoveBase & { kind: CollaborationKind; organisation: string | null; url: string | null };
export type StudyMove = MoveBase & { kind: StudyKind; provider: string | null; url: string | null };
export type PersonMove = MoveBase & { kind: PersonKind; publicProfileUrl: string | null };
export type SkillMove = MoveBase & { kind: SkillKind; resources: ReadonlyArray<string> };

export type Move =
  | ListingMove
  | ProjectMove
  | CollaborationMove
  | StudyMove
  | PersonMove
  | SkillMove;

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

export type DirectionEventType = DirectionEvent['type'];

export const DIRECTION_EVENTS: ReadonlyArray<DirectionEventType> = [
  'DESCRIBE',
  'POINTED',
  'PICK',
  'SCREEN_PASS',
  'SCREEN_HIDE',
  'SCREEN_FLAG',
  'HE_KEEPS',
  'HE_DROPS',
  'PREPARE',
  'RESEARCHED',
  'DRAFTED',
  'HE_EDITS',
  'HE_REVIEWS',
  'HE_APPROVES',
  'HE_CHANGES',
  'HE_SKIPS',
  'HE_MOVED',
  'CONFIRMATION_SEEN',
  'NO_CONFIRMATION',
  'HE_CONFIRMS',
  'DECLINE_SEEN',
  'NEXT_STAGE_SEEN',
  'NO_REPLY',
  'FEEDBACK_RECORDED',
  'BACK',
  'SHOW_TYPE',
  'EDIT',
];

export const AUTOMATED_EVENTS: ReadonlyArray<DirectionEventType> = [
  'DESCRIBE',
  'POINTED',
  'PICK',
  'SCREEN_PASS',
  'SCREEN_HIDE',
  'SCREEN_FLAG',
  'PREPARE',
  'RESEARCHED',
  'DRAFTED',
  'CONFIRMATION_SEEN',
  'NO_CONFIRMATION',
  'DECLINE_SEEN',
  'NEXT_STAGE_SEEN',
  'NO_REPLY',
  'FEEDBACK_RECORDED',
  'SHOW_TYPE',
];

type Ctx = {
  kind: DestinationKind | null;
  id: string | null;
  version: number;
  approvedVersion: number | null;
  record: MoveRecord | null;
  unchecked: ReadonlyArray<string>;
  flagReason: string | null;
  moves: ReadonlyArray<Move>;
  shown: DestinationKind | 'all';
};

const openKind = [
  { target: 'destinationOpen.listing', guard: 'isListing' },
  { target: 'destinationOpen.project', guard: 'isProject' },
  { target: 'destinationOpen.collaboration', guard: 'isCollaboration' },
  { target: 'destinationOpen.study', guard: 'isStudy' },
  { target: 'destinationOpen.person', guard: 'isPerson' },
  { target: 'destinationOpen.skill', guard: 'isSkill' },
] as const;

export const directionMachine = setup({
  types: { context: {} as Ctx, events: {} as DirectionEvent },
  guards: {
    shownTypeHasMoves: ({ context, event }) => {
      if (event.type !== 'SHOW_TYPE') return false;
      return context.moves.some(move => event.kind === 'all' || move.kind === event.kind);
    },
    hasDestinations: ({ event }) => event.type === 'POINTED' && event.destinations > 0 && event.marketUsable,
    canRecordMove: ({ context, event }) =>
      event.type === 'HE_MOVED'
      && (event.record === 'personWord' || event.record === 'destinationConfirmation')
      && context.approvedVersion !== null
      && context.approvedVersion === context.version,
    knownMove: ({ context, event }) =>
      event.type === 'PICK' && context.moves.some(move => move.id === event.id && move.kind === event.kind),
    isListing: ({ context }) => context.kind === 'listing',
    isProject: ({ context }) => context.kind === 'project',
    isCollaboration: ({ context }) => context.kind === 'collaboration',
    isStudy: ({ context }) => context.kind === 'study',
    isPerson: ({ context }) => context.kind === 'person',
    isSkill: ({ context }) => context.kind === 'skill',
  },
  actions: {
    storeMoves: assign(({ event }) => {
      assertEvent(event, 'POINTED');
      return { moves: event.moves ?? [], shown: 'all' as const };
    }),
    showType: assign(({ event }) => {
      assertEvent(event, 'SHOW_TYPE');
      return { shown: event.kind };
    }),
    pick: assign(({ event }) => {
      assertEvent(event, 'PICK');
      return { id: event.id, kind: event.kind, flagReason: null, unchecked: [], record: null };
    }),
    resetAsk: assign(() => ({
      kind: null,
      id: null,
      approvedVersion: null,
      record: null,
      unchecked: [],
      flagReason: null,
      moves: [],
      shown: 'all' as const,
    })),
    flag: assign(({ event }) => {
      assertEvent(event, ['SCREEN_HIDE', 'SCREEN_FLAG']);
      return { flagReason: event.reason };
    }),
    noteUnchecked: assign(({ event }) => {
      assertEvent(event, 'RESEARCHED');
      return { unchecked: event.unchecked };
    }),
    approve: assign(({ context }) => ({ approvedVersion: context.version })),
    edited: assign(({ context }) => ({ version: context.version + 1, approvedVersion: null })),
    recordMove: assign(({ event }) => {
      assertEvent(event, 'HE_MOVED');
      return { record: event.record };
    }),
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
    flagReason: null,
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
        PICK: { target: 'screening', guard: 'knownMove', actions: 'pick' },
        SHOW_TYPE: [
          { target: 'results', guard: 'shownTypeHasMoves', actions: 'showType' },
          { target: 'alternatives', actions: 'showType' },
        ],
        EDIT: { target: 'ask', actions: 'resetAsk' },
      },
    },
    results: {
      on: {
        PICK: { target: 'screening', guard: 'knownMove', actions: 'pick' },
        SHOW_TYPE: [
          { target: 'results', guard: 'shownTypeHasMoves', actions: 'showType' },
          { target: 'alternatives', actions: 'showType' },
        ],
        EDIT: { target: 'ask', actions: 'resetAsk' },
      },
    },
    screening: {
      on: {
        SCREEN_PASS: openKind,
        SCREEN_HIDE: { target: 'flagged', actions: 'flag' },
        SCREEN_FLAG: { target: 'flagged', actions: 'flag' },
      },
    },
    flagged: { on: { HE_KEEPS: openKind, HE_DROPS: 'results' } },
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
        HE_MOVED: { target: 'moved', guard: 'canRecordMove', actions: 'recordMove' },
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
    waiting: { on: { DECLINE_SEEN: 'declined', NEXT_STAGE_SEEN: 'nextStage' } },
    captured: {},
    dropped: { on: { BACK: 'results' } },
  },
});
