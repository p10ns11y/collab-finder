import { match, findPii } from '../packages/core/src/index.ts';
import { parsePool } from '../packages/core/src/pool.ts';
import { fillResult, nextEntry } from '../packages/core/src/ledger.ts';
import { decideRefreshSwap } from '../packages/core/src/refresh.ts';
import { SOURCE_VARIANTS } from '../packages/core/src/errors.ts';
import { Effect } from 'effect';
import { NOW, PROFILE, poolOf, row } from '../tests/helpers/pool.ts';

const failures = [];
const expect = (name, ok) => {
  if (!ok) failures.push(name);
};

expect('parsePool null', parsePool(null).isErr());
expect('parsePool junk', parsePool({ version: 1 }).isErr());
expect('empty description', match({ description: '' }, poolOf(), { now: NOW }).isErr());
expect('short description', match({ description: 'short' }, poolOf(), { now: NOW }).isErr());
expect('pii email', findPii('reach me at person@example.com').length > 0);
expect('pii match refused', match({ description: 'Senior backend engineer email person@example.com Go' }, poolOf(), { now: NOW }).isErr());
expect('out of scope', match({ description: 'gardening teaching patients cooking kitchen retail cashier driving nursing' }, poolOf(), { now: NOW }).isErr());
expect('blank fill', fillResult([{ question: 'q', answer: '' }]).kind === 'Unanswered');
expect('submit without approval', nextEntry([
  { key: 'p1:drafted', postingId: 'p1', state: 'drafted', at: '2026-11-19T20:00:00Z' },
  { key: 'p1:filled', postingId: 'p1', state: 'filled', at: '2026-11-19T20:00:01Z' },
  { key: 'p1:awaiting-submit', postingId: 'p1', state: 'awaiting-submit', at: '2026-11-19T20:00:02Z' },
], 'p1', 'submitting', '2026-11-19T20:00:03Z').isErr());

const before = {
  version: 'v1',
  checkedRange: { from: '2026-11-20', to: '2026-11-20' },
  rows: SOURCE_VARIANTS.map((source, i) => row({ id: `${source}:1`, source, title: 'Senior Backend Engineer' })),
};
const runs = SOURCE_VARIANTS.map(source => ({ source, ok: source !== 'lever' }));
const decided = await Effect.runPromiseExit(decideRefreshSwap(before, before, runs));
expect('partial refresh refused', decided._tag === 'Failure');

if (failures.length > 0) {
  console.error(`rc failures: ${failures.join(', ')}`);
  process.exit(1);
}
console.log('rc malformed-input checks passed');
void PROFILE;
