import { test } from 'node:test';
import assert from 'node:assert/strict';
import fc from 'fast-check';
import { fillResult, nextEntry, type LedgerEntry } from '../../packages/core/src/ledger.ts';
import { match, findPii } from '../../packages/core/src/index.ts';
import { parsePool } from '../../packages/core/src/pool.ts';
import { decideRefreshSwap, MAX_SOURCE_DROP, refreshOnce, type SwapStore } from '../../packages/core/src/refresh.ts';
import { SOURCE_VARIANTS, type Source } from '../../packages/core/src/errors.ts';
import type { PublicPool, PublicRow } from '../../packages/core/src/schema.ts';
import { Effect } from 'effect';
import { NOW, PROFILE, poolOf, row } from '../helpers/pool.ts';

const RUNS = { numRuns: 40, seed: 20261231 };

const sourceRow = (source: Source, n: number, status: PublicRow['status'] = 'open'): PublicRow => row({
  id: `${source}:${n}`,
  source,
  status,
  title: 'Senior Backend Engineer',
});

const fullPool = (version: string, count: number): PublicPool => ({
  version,
  checkedRange: { from: '2026-11-20', to: '2026-11-20' },
  rows: SOURCE_VARIANTS.flatMap(source => Array.from({ length: count }, (_, i) => sourceRow(source, i))),
});

test('INV-001 ResultsNeedPool: parsePool is required before match results', () => {
  assert.equal(parsePool(null).isErr(), true);
  const parsed = parsePool(poolOf());
  assert.equal(parsed.isOk(), true);
  if (!parsed.isOk()) return;
  const result = match(PROFILE, parsed.value, { now: NOW });
  assert.equal(result.isOk() || (result.isErr() && result.error.kind !== 'SchemaInvalid'), true);
});

test('INV-002 PiiNeverMatched: a description with an email is refused', () => {
  fc.assert(fc.property(fc.constantFrom('person@example.com', 'owner@jobs.example.com'), email => {
    const description = `Senior backend engineer contact ${email} for Go and Postgres`;
    assert.ok(findPii(description).length > 0);
    const result = match({ description }, poolOf(), { now: NOW });
    return result.isErr() && result.error.kind === 'PiiDetected';
  }), RUNS);
});

test('INV-003 OutOfScopeNeverResults: gardening prose is OutOfScope', () => {
  const result = match({ description: 'I enjoy gardening teaching patients cooking kitchen retail cashier driving' }, poolOf(), { now: NOW });
  assert.equal(result.isErr(), true);
  if (result.isErr()) assert.equal(result.error.kind, 'OutOfScope');
});

test('INV-004 ShownMatchesForm: reasons never echo a marker from the description', () => {
  const marker = 'zzmarkerzz';
  const result = match({ description: `${PROFILE.description} ${marker}` }, poolOf(), { now: NOW });
  if (result.isErr()) return;
  const rows = [...result.value.groups.fitsNow, ...result.value.groups.stepTowardGoal, ...result.value.groups.stretch];
  assert.equal(rows.every(item => item.reasons.every(reason => !reason.includes(marker))), true);
});

test('INV-005 LikesOnlyReorder: likes keep the same row ids', () => {
  const base = match(PROFILE, poolOf([row(), row({ id: 'ashby:2', company: 'Other' })]), { now: NOW });
  const liked = match({ ...PROFILE, likes: 'Northwind' }, poolOf([row(), row({ id: 'ashby:2', company: 'Other' })]), { now: NOW });
  if (base.isErr() || liked.isErr()) return;
  const ids = (r: typeof base.value) => [...r.groups.fitsNow, ...r.groups.stepTowardGoal, ...r.groups.stretch].map(item => item.id).sort();
  assert.deepEqual(ids(base.value), ids(liked.value));
});

test('INV-006 SubmitOnlyApproved: submitting without approval is refused', () => {
  const ledger: LedgerEntry[] = [
    { key: 'p1:drafted', postingId: 'p1', state: 'drafted', at: '2026-11-19T20:00:00Z' },
    { key: 'p1:filled', postingId: 'p1', state: 'filled', at: '2026-11-19T20:00:01Z' },
    { key: 'p1:awaiting-submit', postingId: 'p1', state: 'awaiting-submit', at: '2026-11-19T20:00:02Z' },
  ];
  const result = nextEntry(ledger, 'p1', 'submitting', '2026-11-19T20:00:03Z');
  assert.equal(result.isErr(), true);
});

test('INV-007 UnansweredStops: blank answers stay Unanswered', () => {
  fc.assert(fc.property(fc.array(fc.record({ question: fc.string({ minLength: 1 }), answer: fc.constantFrom('', '  ', '\n') }), { minLength: 1, maxLength: 4 }), answers => {
    return fillResult(answers).kind === 'Unanswered';
  }), RUNS);
});

test('INV-008 NoDuplicateEntries: repeating the current ledger state writes nothing', () => {
  const ledger: LedgerEntry[] = [{ key: 'p1:drafted', postingId: 'p1', state: 'drafted', at: '2026-11-19T20:00:00Z' }];
  const result = nextEntry(ledger, 'p1', 'drafted', '2026-11-19T20:00:01Z');
  assert.equal(result.isOk(), true);
  if (result.isOk()) assert.equal(result.value, null);
});

test('INV-009 NoRetryFromNeedsCheck: needs-check cannot return to submitting', () => {
  const ledger: LedgerEntry[] = [
    { key: 'p1:drafted', postingId: 'p1', state: 'drafted', at: '2026-11-19T20:00:00Z' },
    { key: 'p1:filled', postingId: 'p1', state: 'filled', at: '2026-11-19T20:00:01Z' },
    { key: 'p1:awaiting-submit', postingId: 'p1', state: 'awaiting-submit', at: '2026-11-19T20:00:02Z' },
    { key: 'p1:submitting', postingId: 'p1', state: 'submitting', at: '2026-11-19T20:00:03Z' },
    { key: 'p1:needs-check', postingId: 'p1', state: 'needs-check', at: '2026-11-19T20:00:04Z' },
  ];
  const retry = nextEntry(ledger, 'p1', 'submitting', '2026-11-19T20:00:05Z');
  assert.equal(retry.isErr(), true);
  const confirm = nextEntry(ledger, 'p1', 'submitted', '2026-11-19T20:00:05Z');
  assert.equal(confirm.isOk(), true);
});

test('INV-010 SwapOnlyAfterFullPass: a failed source refuses the swap', async () => {
  const before = fullPool('v-before', 3);
  const after = fullPool('v-after', 3);
  const runs = SOURCE_VARIANTS.map(source => ({ source, ok: source !== 'ashby' }));
  const decided = await Effect.runPromiseExit(decideRefreshSwap(before, after, runs));
  assert.equal(decided._tag, 'Failure');
});

test('INV-011 EvalRegressed: a lower candidate score keeps the live pool', async () => {
  const before = fullPool('v-before', 3);
  const after = fullPool('v-after', 3);
  let live = before;
  const store: SwapStore = { read: async () => live, swap: async nextPool => { live = nextPool; } };
  const runs = SOURCE_VARIANTS.map(source => ({ source, ok: true }));
  const out = await refreshOnce(store, { pool: after, runs }, async pool => (pool.version === 'v-before' ? 10 : 9));
  assert.equal(out.swapped, false);
  assert.equal(live.version, 'v-before');
});

test('INV-012 PartialRefresh: a count drop past MAX_SOURCE_DROP refuses the swap', async () => {
  const before = fullPool('v-before', 10);
  const after = fullPool('v-after', 10);
  after.rows = after.rows.filter(item => item.source !== 'ashby' || Number(item.id.split(':')[1]) < 10 * (1 - MAX_SOURCE_DROP) - 1);
  const runs = SOURCE_VARIANTS.map(source => ({ source, ok: true }));
  const decided = await Effect.runPromiseExit(decideRefreshSwap(before, after, runs));
  assert.equal(decided._tag, 'Failure');
});

test('INV-013 closed rows never appear in any match group', () => {
  fc.assert(fc.property(fc.constantFrom('closed', 'open'), status => {
    const pool = poolOf([row({ status }), row({ id: 'ashby:2', status: 'open', company: 'Other' })]);
    const result = match(PROFILE, pool, { now: NOW });
    if (result.isErr()) return true;
    const ids = [...result.value.groups.fitsNow, ...result.value.groups.stepTowardGoal, ...result.value.groups.stretch].map(item => item.id);
    return status === 'open' || !ids.includes('ashby:1');
  }), RUNS);
});

test('INV-014 match output is byte-identical on rerun', () => {
  const first = match(PROFILE, poolOf(), { now: NOW });
  const second = match(PROFILE, poolOf(), { now: NOW });
  assert.equal(JSON.stringify(first), JSON.stringify(second));
});

test('INV-015 a pool row with a personal key is rejected whole', () => {
  const raw = { ...poolOf(), rows: [{ ...row(), fit_score: 1 }] };
  const parsed = parsePool(raw);
  assert.equal(parsed.isErr(), true);
});
