import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { match, parsePool, SCORE_BUCKET, traceRaw, traceShown, type MatchProfile, type PublicPool } from '../src/index.ts';
import { runMatch } from '../src/surface.ts';

const pool = parsePool(JSON.parse(readFileSync(new URL('../fixtures/pool.sample.json', import.meta.url), 'utf8')))._unsafeUnwrap();
const now = new Date('2026-11-19T20:00:00Z');
const PERSONAS: MatchProfile[] = [
  { description: 'Staff backend engineer with Go and Postgres, distributed systems', goal: 'AI infrastructure', region: 'EU' },
  { description: 'Senior full-stack engineer, TypeScript and React, 8 years', goal: 'agentic AI products', region: 'SE' },
  { description: 'Senior platform engineer, Kubernetes and cloud infrastructure', remote: 'remote' },
  { description: 'Software engineer with 6 years of experience building web apps' },
];

const rowsOf = (r: ReturnType<typeof match>) => {
  const v = r._unsafeUnwrap();
  return [...v.groups.fitsNow, ...v.groups.stepTowardGoal, ...v.groups.stretch];
};

test('every synthetic-pool result has a trace whose points sum to the raw score and whose rounding gives the shown score', () => {
  for (const p of PERSONAS) {
    const rows = rowsOf(match(p, pool, { now, limit: pool.rows.length }));
    assert.ok(rows.length > 0, p.description);
    for (const row of rows) {
      assert.equal(traceRaw(row.trace.steps), row.trace.raw, row.id);
      assert.equal(row.trace.shown, traceShown(row.trace.raw), row.id);
      assert.equal(row.trace.rounding, row.trace.shown - row.trace.raw, row.id);
      assert.equal(row.score, row.trace.shown, row.id);
      assert.equal(Math.abs(row.score % SCORE_BUCKET), 0, row.id);
      assert.ok(row.trace.steps.length > 0, row.id);
    }
  }
});

test('the trace names adjustments outside the seven fixed weights', () => {
  const rows = rowsOf(match(PERSONAS[0]!, pool, { now, limit: pool.rows.length }));
  const factors = new Set(rows.flatMap(r => r.trace.steps.map(s => s.factor)));
  assert.ok(factors.has('title') || factors.has('covered') || factors.has('skills') || factors.has('generic'));
  assert.ok([...factors].some(f => ['place', 'tagDepth', 'level', 'unknownLevel', 'unknownRegion', 'unknownRemote', 'postingStatus', 'remoteConfirmed', 'narrowed', 'skillList'].includes(f)));
});

test('web match and MCP match_roles return the same traces', () => {
  const input = PERSONAS[0]!;
  const web = match(input, pool, { now, limit: pool.rows.length })._unsafeUnwrap();
  const mcp = runMatch(input, pool, now);
  assert.equal(mcp.ok, true);
  if (!mcp.ok) return;
  const webRows = [...web.groups.fitsNow, ...web.groups.stepTowardGoal, ...web.groups.stretch];
  const mcpRows = [...mcp.value.groups.fitsNow, ...mcp.value.groups.stepTowardGoal, ...mcp.value.groups.stretch];
  assert.deepEqual(mcpRows.map(r => r.trace), webRows.map(r => r.trace));
  assert.deepEqual(mcp.value.hidden, web.hidden);
});

const base = { source: 'synthetic', company: 'Northwind', url: 'https://jobs.example.com/n', location: 'Stockholm', remote: 'onsite' as const, region: 'SE', role_tags: ['backend'], seniority: 'senior', posted_at: null, status: 'open' as const, status_checked_at: '2026-11-18T08:00:00Z' };

const mini = (rows: PublicPool['rows']): PublicPool => ({ version: 'v0-sample-synthetic', checkedRange: { from: '2026-11-19T19:42:26Z', to: '2026-11-19T19:42:26Z' }, rows });

test('an on-site role in an excluded city is hidden with that reason', () => {
  const rows = [
    { ...base, id: 'keep', title: 'Senior Backend Engineer', location: 'Gothenburg', url: 'https://jobs.example.com/keep' },
    { ...base, id: 'hide', title: 'Senior Backend Engineer', location: 'Stockholm', url: 'https://jobs.example.com/hide' },
  ];
  const r = match({ description: 'Senior backend engineer with Go and Postgres', cities: ['Gothenburg'] }, mini(rows), { now })._unsafeUnwrap();
  assert.ok(![...r.groups.fitsNow, ...r.groups.stepTowardGoal, ...r.groups.stretch].some(x => x.id === 'hide'));
  assert.equal(r.hidden.find(h => h.id === 'hide')?.reason, 'onsite-excluded-city');
});

test('a role that needs unavailable sponsorship is hidden; missing sponsorship data only warns', () => {
  const rows = [
    { ...base, id: 'no', title: 'Senior Backend Engineer', remote: 'hybrid' as const, visa_sponsorship: false, url: 'https://jobs.example.com/no' },
    { ...base, id: 'unk', title: 'Senior Backend Engineer, Platform', remote: 'hybrid' as const, url: 'https://jobs.example.com/unk' },
    { ...base, id: 'yes', title: 'Senior Backend Engineer, Data', remote: 'hybrid' as const, visa_sponsorship: true, url: 'https://jobs.example.com/yes' },
  ];
  const r = match({ description: 'Senior backend engineer with Go and Postgres', needsSponsorship: true, workAuthorizedIn: ['US'] }, mini(rows), { now, limit: 10 })._unsafeUnwrap();
  const shown = [...r.groups.fitsNow, ...r.groups.stepTowardGoal, ...r.groups.stretch].map(x => x.id);
  assert.ok(!shown.includes('no'));
  assert.equal(r.hidden.find(h => h.id === 'no')?.reason, 'no-sponsorship');
  assert.ok(shown.includes('unk'));
  assert.ok(r.warnings.some(w => w.kind === 'SponsorshipUnknown' && w.ids.includes('unk')));
  assert.ok(shown.includes('yes'));
});

test('a duplicate URL is hidden with the duplicate reason', () => {
  const rows = [
    { ...base, id: 'a', title: 'Senior Backend Engineer', remote: 'remote' as const, url: 'https://jobs.example.com/same' },
    { ...base, id: 'b', title: 'Senior Backend Engineer', remote: 'remote' as const, url: 'https://jobs.example.com/same' },
  ];
  const r = match({ description: 'Senior backend engineer with Go and Postgres' }, mini(rows), { now })._unsafeUnwrap();
  assert.equal(r.hidden.find(h => h.id === 'b')?.reason, 'duplicate');
});
