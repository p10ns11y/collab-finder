import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createActor } from 'xstate';
import { nextEntry, type LedgerEntry, type OwnerApproval } from '../../packages/core/src/ledger.ts';
import { refreshOnce, type SwapStore } from '../../packages/core/src/refresh.ts';
import { SOURCE_VARIANTS, type Source } from '../../packages/core/src/errors.ts';
import type { PublicPool, PublicRow } from '../../packages/core/src/schema.ts';
import {
  directionMachine,
  stateKeyOf,
  type DestinationKind,
  type DirectionEvent,
  type Move,
} from '../../apps/web/src/direction-machine.ts';
import { row } from '../helpers/pool.ts';

const moveOf = (kind: DestinationKind, id = `${kind}-1`): Move => {
  const base = {
    id,
    title: `${kind} move`,
    source: 'bundled',
    postedAt: '2026-11-22',
    checkedAt: '2026-12-31',
    reason: 'Moves the stated direction forward.',
  };
  switch (kind) {
    case 'listing': return { ...base, kind, organisation: 'Northwind', url: 'https://jobs.example.com/1' };
    case 'project': return { ...base, kind, organisation: 'Open storage', url: 'https://projects.example.com/1' };
    case 'collaboration': return { ...base, kind, organisation: null, url: null };
    case 'study': return { ...base, kind, provider: 'Open course', url: 'https://study.example.com/1' };
    case 'person': return { ...base, kind, publicProfileUrl: 'https://people.example.com/1' };
    case 'skill': return { ...base, kind, resources: ['distributed storage notes'] };
    default: {
      const exhaustive: never = kind;
      return exhaustive;
    }
  }
};

const listing = moveOf('listing');

const start = () => createActor(directionMachine).start();
const keyOf = (actor: ReturnType<typeof start>) => stateKeyOf(actor.getSnapshot().value);

const send = (actor: ReturnType<typeof start>, event: DirectionEvent) => {
  actor.send(event);
};

const toResults = () => {
  const actor = start();
  send(actor, { type: 'DESCRIBE', text: 'backend systems' });
  send(actor, { type: 'POINTED', destinations: 1, marketUsable: true, moves: [listing] });
  return actor;
};

const toApproved = () => {
  const actor = toResults();
  send(actor, { type: 'PICK', id: listing.id, kind: 'listing' });
  send(actor, { type: 'SCREEN_PASS' });
  send(actor, { type: 'PREPARE' });
  send(actor, { type: 'RESEARCHED', unchecked: ['company facts'] });
  send(actor, { type: 'DRAFTED' });
  send(actor, { type: 'HE_REVIEWS' });
  send(actor, { type: 'HE_APPROVES' });
  return actor;
};

const approval = (postingId: string): OwnerApproval => ({
  id: 'batch-1',
  postingId,
  approvedBy: 'owner',
  approvedAt: '2026-11-19T20:00:00Z',
  expiresAt: '2026-11-20T20:00:00Z',
} as OwnerApproval);

const ledgerTo = (states: ReadonlyArray<LedgerEntry['state']>): LedgerEntry[] =>
  states.map((state, i) => ({
    key: `p1:${state}`,
    postingId: 'p1',
    state,
    at: `2026-11-19T20:00:0${i}Z`,
  }));

const sourceRow = (source: Source, n: number): PublicRow => row({
  id: `${source}:${n}`,
  source,
  title: 'Senior Backend Engineer',
});

const fullPool = (version: string, count: number): PublicPool => ({
  version,
  checkedRange: { from: '2026-11-20', to: '2026-11-20' },
  rows: SOURCE_VARIANTS.flatMap(source => Array.from({ length: count }, (_, i) => sourceRow(source, i))),
});

test('INV-016 HE_MOVED is refused until HE_APPROVES records the pack version', () => {
  const actor = toResults();
  send(actor, { type: 'PICK', id: listing.id, kind: 'listing' });
  send(actor, { type: 'SCREEN_PASS' });
  send(actor, { type: 'PREPARE' });
  send(actor, { type: 'RESEARCHED', unchecked: [] });
  send(actor, { type: 'DRAFTED' });
  send(actor, { type: 'HE_REVIEWS' });
  send(actor, { type: 'HE_MOVED', record: 'personWord' });
  assert.equal(keyOf(actor), 'awaitingApproval');
});

test('INV-017 EDIT from results returns the direction machine to ask', () => {
  const actor = toResults();
  send(actor, { type: 'EDIT' });
  assert.equal(keyOf(actor), 'ask');
});

test('INV-018 the direction machine starts in ask', () => {
  assert.equal(keyOf(start()), 'ask');
});

test('TR-001 ask DESCRIBE pointing', () => {
  const actor = start();
  send(actor, { type: 'DESCRIBE', text: 'backend systems' });
  assert.equal(keyOf(actor), 'pointing');
});

test('TR-002 pointing POINTED results when destinations exist', () => {
  const actor = start();
  send(actor, { type: 'DESCRIBE', text: 'backend systems' });
  send(actor, { type: 'POINTED', destinations: 1, marketUsable: true, moves: [listing] });
  assert.equal(keyOf(actor), 'results');
});

test('TR-003 pointing POINTED alternatives when destinations are missing', () => {
  const actor = start();
  send(actor, { type: 'DESCRIBE', text: 'backend systems' });
  send(actor, { type: 'POINTED', destinations: 0, marketUsable: true, moves: [] });
  assert.equal(keyOf(actor), 'alternatives');
});

test('TR-004 results PICK screening', () => {
  const actor = toResults();
  send(actor, { type: 'PICK', id: listing.id, kind: 'listing' });
  assert.equal(keyOf(actor), 'screening');
});

test('TR-005 screening SCREEN_PASS destinationOpen.listing', () => {
  const actor = toResults();
  send(actor, { type: 'PICK', id: listing.id, kind: 'listing' });
  send(actor, { type: 'SCREEN_PASS' });
  assert.equal(keyOf(actor), 'destinationOpen.listing');
});

test('TR-006 destinationOpen.listing PREPARE researching', () => {
  const actor = toResults();
  send(actor, { type: 'PICK', id: listing.id, kind: 'listing' });
  send(actor, { type: 'SCREEN_PASS' });
  send(actor, { type: 'PREPARE' });
  assert.equal(keyOf(actor), 'researching');
});

test('TR-007 researching RESEARCHED packDraft', () => {
  const actor = toResults();
  send(actor, { type: 'PICK', id: listing.id, kind: 'listing' });
  send(actor, { type: 'SCREEN_PASS' });
  send(actor, { type: 'PREPARE' });
  send(actor, { type: 'RESEARCHED', unchecked: [] });
  assert.equal(keyOf(actor), 'packDraft');
});

test('TR-008 packDraft DRAFTED packPreview', () => {
  const actor = toResults();
  send(actor, { type: 'PICK', id: listing.id, kind: 'listing' });
  send(actor, { type: 'SCREEN_PASS' });
  send(actor, { type: 'PREPARE' });
  send(actor, { type: 'RESEARCHED', unchecked: [] });
  send(actor, { type: 'DRAFTED' });
  assert.equal(keyOf(actor), 'packPreview');
});

test('TR-009 packPreview HE_REVIEWS awaitingApproval', () => {
  const actor = toResults();
  send(actor, { type: 'PICK', id: listing.id, kind: 'listing' });
  send(actor, { type: 'SCREEN_PASS' });
  send(actor, { type: 'PREPARE' });
  send(actor, { type: 'RESEARCHED', unchecked: [] });
  send(actor, { type: 'DRAFTED' });
  send(actor, { type: 'HE_REVIEWS' });
  assert.equal(keyOf(actor), 'awaitingApproval');
});

test('TR-010 awaitingApproval HE_APPROVES approved', () => {
  assert.equal(keyOf(toApproved()), 'approved');
});

test('TR-011 approved HE_MOVED moved', () => {
  const actor = toApproved();
  send(actor, { type: 'HE_MOVED', record: 'personWord' });
  assert.equal(keyOf(actor), 'moved');
});

test('TR-012 results EDIT ask', () => {
  const actor = toResults();
  send(actor, { type: 'EDIT' });
  assert.equal(keyOf(actor), 'ask');
});

test('TR-016 none drafted', () => {
  const entry = nextEntry([], 'p1', 'drafted', '2026-11-19T20:00:00Z');
  assert.equal(entry.isOk(), true);
  if (entry.isOk()) assert.equal(entry.value?.state, 'drafted');
});

test('TR-017 awaiting-submit submitting with owner approval', () => {
  const entry = nextEntry(ledgerTo(['drafted', 'filled', 'awaiting-submit']), 'p1', 'submitting', '2026-11-19T20:00:03Z', approval('p1'));
  assert.equal(entry.isOk(), true);
  if (entry.isOk()) assert.equal(entry.value?.state, 'submitting');
});

test('TR-018 submitting needs-check', () => {
  const entry = nextEntry(ledgerTo(['drafted', 'filled', 'awaiting-submit', 'submitting']), 'p1', 'needs-check', '2026-11-19T20:00:04Z');
  assert.equal(entry.isOk(), true);
  if (entry.isOk()) assert.equal(entry.value?.state, 'needs-check');
});

test('TR-019 failed source run leaves the live pool unchanged', async () => {
  const before = fullPool('v-before', 4);
  const after = fullPool('v-after', 4);
  let live = before;
  const store: SwapStore = { read: async () => live, swap: async nextPool => { live = nextPool; } };
  const runs = SOURCE_VARIANTS.map(source => ({ source, ok: source !== 'lever' }));
  const out = await refreshOnce(store, { pool: after, runs }, async () => 10);
  assert.equal(out.swapped, false);
  assert.equal(live.version, 'v-before');
});
