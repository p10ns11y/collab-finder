import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fdeDemoted, hasSkillPairing, match, orderByPlace, placePrefsFrom, type MatchRow, type PublicPool, type PublicRow } from '../src/index.ts';

const now = new Date('2026-12-31T00:00:00Z');

const row = (id: string, title: string, extra: Partial<PublicRow> = {}): PublicRow => ({
  id,
  source: 'synthetic',
  company: 'Northwind',
  title,
  url: `https://jobs.example.com/${id}`,
  location: 'Stockholm, Sweden',
  remote: 'hybrid',
  region: 'SE',
  role_tags: ['software'],
  seniority: 'senior',
  posted_at: '2026-12-28',
  status: 'open',
  status_checked_at: '2026-12-30T00:00:00Z',
  ...extra,
});

const pool = (rows: PublicRow[]): PublicPool => ({
  version: 'study-fold-synthetic',
  checkedRange: { from: '2026-12-30T00:00:00Z', to: '2026-12-30T00:00:00Z' },
  rows,
});

const listed = (r: ReturnType<typeof match>): MatchRow[] => {
  if (r.isErr()) return [];
  const v = r.value;
  return [...v.groups.fitsNow, ...v.groups.stepTowardGoal, ...v.groups.stretch];
};

test('role-fit title keywords match Agentic Consumer Experience and miss an unrelated title', () => {
  const profile = { description: 'Senior engineer focused on AI Implementation Specialist work and agentic consumer products, with TypeScript.' };
  const hit = listed(match(profile, pool([row('hit', 'Senior Product Engineer, Agentic Consumer Experience')]), { now, limit: 10 }));
  const miss = listed(match(profile, pool([row('miss', 'Senior Backend Engineer, Payments Ledger')]), { now, limit: 10 }));
  assert.ok(hit.some(x => x.id === 'hit' && x.reasons.some(z => z.startsWith('Title matches what you do:'))), JSON.stringify(hit));
  assert.equal(miss.some(x => x.id === 'miss' && x.reasons.some(z => z.startsWith('Title matches what you do:'))), false);
  const specialist = listed(match(profile, pool([row('spec', 'AI Implementation Specialist')]), { now, limit: 10 }));
  const solutions = listed(match(profile, pool([row('sol', 'AI Solutions Engineer')]), { now, limit: 10 }));
  const consumer = listed(match(profile, pool([row('cons', 'Engineer, Agentic Consumer')]), { now, limit: 10 }));
  assert.ok(specialist.some(x => x.reasons.some(z => z.startsWith('Title matches what you do:'))));
  assert.ok(solutions.some(x => x.reasons.some(z => z.startsWith('Title matches what you do:'))));
  assert.ok(consumer.some(x => x.reasons.some(z => z.startsWith('Title matches what you do:'))));
});

test('shared Python LLM SQL TypeScript pairing ranks higher and stays off visible score, label, reason and trace', () => {
  const profile = { description: 'Senior software engineer using Python, LLM, SQL and TypeScript every day.' };
  const shared = row('shared', 'Senior Software Engineer', { summary: 'Stack is Python, LLM, SQL and TypeScript.', company: 'Alpha' });
  const plain = row('plain', 'Senior Software Engineer', { summary: 'Stack is Python, SQL and TypeScript.', company: 'Beta' });
  const rows = listed(match(profile, pool([plain, shared]), { now, limit: 10 }));
  assert.equal(rows[0]?.id, 'shared');
  assert.equal(rows[1]?.id, 'plain');
  assert.equal(hasSkillPairing('Python LLM SQL TypeScript'), true);
  assert.equal(hasSkillPairing('Python LLM SQL TS'), false);
  assert.equal(rows[0]?.score, rows[1]?.score);
  const blob = JSON.stringify(rows);
  assert.equal(/pairing|python \+ llm|llm \+ sql/i.test(blob), false);
  for (const item of rows) {
    assert.equal(item.reasons.some(r => /python|llm|sql|typescript|pairing/i.test(r)), false);
    assert.equal(item.trace.steps.some(s => /pair/i.test(s.factor) || /pair/i.test(s.detail)), false);
  }
});

test('FDE rows older than 7 days or with unknown posted date rank after fresh rows and stay listed', () => {
  const prefs = placePrefsFrom({
    description: 'Senior software engineer in Stockholm.',
    cities: ['Stockholm'],
    workAuthorizedIn: ['SE'],
  });
  const rows = [
    { id: 'fresh-a', title: 'Senior Software Engineer', postedAt: '2026-12-29', region: 'SE', remote: 'hybrid' as const, location: 'Stockholm, Sweden' },
    { id: 'fde-3', title: 'Forward Deployed Engineer', postedAt: '2026-12-28', region: 'SE', remote: 'hybrid' as const, location: 'Stockholm, Sweden' },
    { id: 'fresh-b', title: 'Senior Software Engineer, Platform', postedAt: '2026-12-30', region: 'SE', remote: 'hybrid' as const, location: 'Stockholm, Sweden' },
    { id: 'fde-40', title: 'Forward Deployed Engineer, EU', postedAt: '2026-11-21', region: 'SE', remote: 'hybrid' as const, location: 'Stockholm, Sweden' },
    { id: 'fde-unk', title: 'FDE, Nordics', postedAt: null, region: 'SE', remote: 'hybrid' as const, location: 'Stockholm, Sweden' },
  ];
  const ranked = orderByPlace(rows, prefs, () => false, r => fdeDemoted(r.title, r.postedAt, now));
  const ids = ranked.map(r => r.id);
  assert.deepEqual(ids.slice(0, 3).sort(), ['fde-3', 'fresh-a', 'fresh-b']);
  assert.deepEqual(ids.slice(3), ['fde-40', 'fde-unk']);
  assert.equal(ids.includes('fde-3') && ids.includes('fde-40') && ids.includes('fde-unk'), true);
  assert.ok(ids.indexOf('fde-3') < ids.indexOf('fde-40'));
  assert.ok(ids.indexOf('fresh-a') < ids.indexOf('fde-40'));
  assert.ok(ids.indexOf('fresh-b') < ids.indexOf('fde-unk'));
});

test('a 90-day row ranks below a 12-day FDE row', () => {
  const prefs = placePrefsFrom({
    description: 'Senior software engineer in Stockholm.',
    cities: ['Stockholm'],
    workAuthorizedIn: ['SE'],
  });
  const rows = [
    { id: 'fresh', title: 'Senior Software Engineer', postedAt: '2026-12-29', region: 'SE', remote: 'hybrid' as const, location: 'Stockholm, Sweden' },
    { id: 'fde-12', title: 'Forward Deployed Engineer', postedAt: '2026-12-19', region: 'SE', remote: 'hybrid' as const, location: 'Stockholm, Sweden' },
    { id: 'old-90', title: 'Senior Software Engineer, Platform', postedAt: '2026-10-02', region: 'SE', remote: 'hybrid' as const, location: 'Stockholm, Sweden' },
    { id: 'us-fresh', title: 'Senior Software Engineer', postedAt: '2026-12-30', region: 'US', remote: 'hybrid' as const, location: 'Austin, Texas' },
  ];
  const ageOf = (postedAt: string | null): number | null => {
    if (!postedAt) return null;
    return Math.max(0, Math.floor((now.getTime() - Date.parse(postedAt)) / 86_400_000));
  };
  const ranked = orderByPlace(
    rows,
    prefs,
    r => {
      const age = ageOf(r.postedAt);
      return age !== null && age >= 90;
    },
    r => fdeDemoted(r.title, r.postedAt, now),
  );
  const ids = ranked.map(r => r.id);
  assert.ok(ids.indexOf('fde-12') < ids.indexOf('old-90'));
  assert.ok(ids.indexOf('fresh') < ids.indexOf('fde-12'));
  assert.ok(ids.indexOf('old-90') < ids.indexOf('us-fresh'));
});
