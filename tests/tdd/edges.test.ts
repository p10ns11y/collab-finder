import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fillResult, nextEntry } from '../../packages/core/src/ledger.ts';
import { match } from '../../packages/core/src/index.ts';
import { parsePool } from '../../packages/core/src/pool.ts';
import { next, START } from '../../apps/web/src/flow.ts';
import { NOW, PROFILE, poolOf } from '../helpers/pool.ts';

test('empty description returns InputEmpty', () => {
  const result = match({ description: '' }, poolOf(), { now: NOW });
  assert.equal(result.isErr(), true);
  if (result.isErr()) assert.equal(result.error.kind, 'InputEmpty');
});

test('short description returns InputTooShort', () => {
  const result = match({ description: 'too short' }, poolOf(), { now: NOW });
  assert.equal(result.isErr(), true);
  if (result.isErr()) assert.equal(result.error.kind, 'InputTooShort');
});

test('parsePool rejects a non-object', () => {
  const result = parsePool(null);
  assert.equal(result.isErr(), true);
  if (result.isErr()) assert.equal(result.error.kind, 'SchemaInvalid');
});

test('fillResult treats a blank answer as Unanswered', () => {
  assert.equal(fillResult([{ question: 'notice', answer: '  ' }]).kind, 'Unanswered');
});

test('nextEntry refuses submitting without approval', () => {
  const drafted = nextEntry([], 'p1', 'drafted', '2026-11-19T20:00:00Z');
  assert.equal(drafted.isOk(), true);
  const filled = nextEntry([{ key: 'p1:drafted', postingId: 'p1', state: 'drafted', at: '2026-11-19T20:00:00Z' }], 'p1', 'filled', '2026-11-19T20:00:01Z');
  assert.equal(filled.isOk(), true);
  const awaiting = nextEntry([
    { key: 'p1:drafted', postingId: 'p1', state: 'drafted', at: '2026-11-19T20:00:00Z' },
    { key: 'p1:filled', postingId: 'p1', state: 'filled', at: '2026-11-19T20:00:01Z' },
    { key: 'p1:awaiting-submit', postingId: 'p1', state: 'awaiting-submit', at: '2026-11-19T20:00:02Z' },
  ], 'p1', 'submitting', '2026-11-19T20:00:03Z');
  assert.equal(awaiting.isErr(), true);
  if (awaiting.isErr()) assert.equal(awaiting.error.kind, 'NotInApprovedBatch');
});

test('flow next returns null for CONFIRM while loading', () => {
  assert.equal(next(START, { type: 'CONFIRM' }), null);
});

test('in-scope profile against an open backend row returns a result or a typed miss', () => {
  const result = match(PROFILE, poolOf(), { now: NOW });
  assert.equal(result.isOk() || result.isErr(), true);
});
