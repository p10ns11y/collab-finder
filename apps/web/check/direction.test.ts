import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createActor } from 'xstate';
import { parsePool, STALE_DAYS, type PublicPool } from '../../../packages/core/src/index.ts';
import { UNCHECKED_POINTING } from '../src/connector-registry.ts';
import { createConnectorRegistry, type Connector } from '../src/connectors.ts';
import { buildDirection, buildDirectionPack, formatDateShort, formatPoolStaleWarning, isLikelyStale, parsePastedMove, postedLabel } from '../src/direction-data.ts';
import { DESTINATION_KINDS, directionMachine, stateKeyOf, type DestinationKind } from '../src/direction-machine.ts';
import { BUNDLED_CATALOG, createFixtureCatalogConnector } from '../tests/fixtures/direction-catalog.fixture.ts';
import {
  deleteTrackedRecords,
  EMPTY_ABOUT_ME,
  enableTracking,
  exportTrackedJson,
  isTrackingOptedIn,
  readTrackedMoves,
  saveTrackedMove,
} from '../src/tracking-store.ts';

const here = (p: string) => fileURLToPath(new URL(p, import.meta.url));
const samplePool = (): PublicPool =>
  parsePool(JSON.parse(readFileSync(here('../../../packages/core/fixtures/pool.sample.json'), 'utf8')))._unsafeUnwrap();

const walk = (dir: string, out: string[] = []): string[] => {
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) walk(full, out);
    else out.push(full);
  }
  return out;
};

test('KD-26: dark tokens exist in source tokens.json and never ship in dist CSS, HTML or scripts', () => {
  const tokens = JSON.parse(readFileSync(here('../src/tokens.json'), 'utf8')) as { dark?: Record<string, string> };
  assert.deepEqual(tokens.dark, {
    surface: 'oklch(0.175 0.014 252)',
    raised: 'oklch(0.220 0.016 252)',
    text: 'oklch(0.955 0.006 248)',
    muted: 'oklch(0.740 0.018 250)',
    accent: 'oklch(0.720 0.135 256)',
  });
  const dist = here('../dist');
  assert.ok(existsSync(dist), 'dist must exist');
  const shipped = walk(dist).filter(f => /\.(css|html|js)$/.test(f));
  assert.ok(shipped.length > 0);
  const forbidden = [
    /prefers-color-scheme\s*:\s*dark/i,
    /color-scheme\s*:\s*dark/i,
    /light-dark\s*\(/i,
    /--dark-/i,
    /oklch\(\s*0\.175\b/i,
    /oklch\(\s*0\.220?\b/i,
    /#10151c/i,
    /#18202a/i,
    /#eef2f7/i,
    /#9eabb9/i,
    /#6da2f8/i,
    /#f3ede4/i,
    /#0f5c50/i,
    /#fff9f0/i,
    /#eae2d4/i,
    /#c6e3e6/i,
    /#141210/i,
    /#1d1a17/i,
    /#f1ebe2/i,
    /#b9b0a4/i,
    /#7fd1bf/i,
    /#6f675c/i,
    /#0b1020/i,
  ];
  for (const file of shipped) {
    const body = readFileSync(file, 'utf8');
    for (const pattern of forbidden) {
      assert.doesNotMatch(body, pattern, `${file} leaked dark or old theme style ${pattern}`);
    }
  }
  assert.match(readFileSync(join(dist, 'index.html'), 'utf8'), /name="color-scheme"\s+content="light"/);
  assert.match(readFileSync(join(dist, 'privacy.html'), 'utf8'), /name="color-scheme"\s+content="light"/);
  assert.match(readFileSync(join(dist, 'legal.css'), 'utf8'), /color-scheme:\s*light/);
});

test('KD-08 & KD-18: native-first markup, no transition: all, no Hidden roles, no Apply button on filters', () => {
  const srcFiles = walk(here('../src')).filter(f => /\.(ts|tsx|css)$/.test(f));
  for (const file of srcFiles) {
    const text = readFileSync(file, 'utf8');
    assert.doesNotMatch(text, /\btransition-all\b|transition\s*:\s*all\b/, file);
    if (file.endsWith('.tsx')) {
      assert.doesNotMatch(text, /<(?:div|span)\b[^>]*onClick=/, file);
    }
  }
  const directionFiles = [
    '../src/results-screen.tsx',
    '../src/direction-stage.tsx',
    '../src/direction-move-card.tsx',
    '../src/direction-pack.tsx',
    '../src/direction-tracking.tsx',
  ];
  for (const rel of directionFiles) {
    const text = readFileSync(here(rel), 'utf8');
    assert.doesNotMatch(text, /Hidden roles/i, rel);
    assert.doesNotMatch(text, />\s*Apply\s*</, rel);
  }
  assert.match(readFileSync(here('../src/direction-stage.tsx'), 'utf8'), />\s*Show results\s*</);
});

test('KD-12: directionMachine refuses product auto-moves, requires person or confirmation, and clears approval on edit', () => {
  const actor = createActor(directionMachine).start();
  actor.send({ type: 'DESCRIBE', text: 'Senior backend engineer, Go and Postgres' });
  actor.send({
    type: 'POINTED',
    destinations: 1,
    marketUsable: true,
    moves: [{
      id: 'm1',
      kind: 'listing',
      title: 'Backend Engineer',
      source: 'pool',
      postedAt: '2026-11-10',
      checkedAt: '2026-11-19',
      reason: 'Fits your Go work.',
      organisation: 'Example Org',
      url: 'https://example.com/1',
    }],
  });
  actor.send({ type: 'PICK', id: 'm1', kind: 'listing' });
  actor.send({ type: 'SCREEN_PASS' });
  assert.equal(stateKeyOf(actor.getSnapshot().value), 'destinationOpen.listing');
  actor.send({ type: 'PREPARE' });
  actor.send({ type: 'RESEARCHED', unchecked: ['Company facts not checked'] });
  actor.send({ type: 'DRAFTED' });
  actor.send({ type: 'HE_REVIEWS' });
  actor.send({ type: 'HE_APPROVES' });
  assert.equal(stateKeyOf(actor.getSnapshot().value), 'approved');
  assert.equal(actor.getSnapshot().context.approvedVersion, 0);

  actor.send({ type: 'HE_MOVED', record: 'auto' as never });
  assert.equal(stateKeyOf(actor.getSnapshot().value), 'approved');

  actor.send({ type: 'HE_CHANGES' });
  assert.equal(stateKeyOf(actor.getSnapshot().value), 'packPreview');
  assert.equal(actor.getSnapshot().context.approvedVersion, null);
  assert.equal(actor.getSnapshot().context.version, 1);

  actor.send({ type: 'HE_REVIEWS' });
  actor.send({ type: 'HE_APPROVES' });
  assert.equal(actor.getSnapshot().context.approvedVersion, 1);
  actor.send({ type: 'HE_MOVED', record: 'personWord' });
  assert.equal(stateKeyOf(actor.getSnapshot().value), 'moved');
  actor.send({ type: 'CONFIRMATION_SEEN' });
  assert.equal(stateKeyOf(actor.getSnapshot().value), 'watching');
  actor.send({ type: 'NEXT_STAGE_SEEN' });
  assert.equal(stateKeyOf(actor.getSnapshot().value), 'nextStage');
  actor.stop();
});

test('KD-16 & KD-17: missing posted date shows Posted: Unknown, stale moves demote, second org move is flagged', () => {
  assert.equal(postedLabel(null), 'Posted: Unknown');
  assert.equal(isLikelyStale('2026-08-01', '2026-11-19T00:00:00Z', new Date('2026-12-31T00:00:00Z')), true);
  assert.equal(isLikelyStale('2026-11-15', '2026-11-19T00:00:00Z', new Date('2026-12-31T00:00:00Z')), false);

  const pool: PublicPool = {
    version: 'test-v1',
    checkedRange: { from: '2026-12-20T00:00:00Z', to: '2026-12-20T00:00:00Z' },
    rows: [
      {
        id: 'old-1',
        source: 'greenhouse',
        company: 'Alpha Corp',
        title: 'Senior Backend Engineer, Go',
        url: 'https://jobs.example.com/alpha/1',
        location: 'Berlin, Germany',
        remote: 'remote',
        region: 'EU',
        role_tags: ['backend', 'go'],
        seniority: 'senior',
        posted_at: '2026-05-01',
        status: 'open',
        status_checked_at: '2026-12-20T00:00:00Z',
      },
      {
        id: 'fresh-1',
        source: 'greenhouse',
        company: 'Beta Systems',
        title: 'Senior Backend Engineer, Go',
        url: 'https://jobs.example.com/beta/1',
        location: 'Berlin, Germany',
        remote: 'remote',
        region: 'EU',
        role_tags: ['backend', 'go'],
        seniority: 'senior',
        posted_at: '2026-12-15',
        status: 'open',
        status_checked_at: '2026-12-20T00:00:00Z',
      },
      {
        id: 'beta-2',
        source: 'greenhouse',
        company: 'Beta Systems',
        title: 'Staff Backend Engineer, Postgres',
        url: 'https://jobs.example.com/beta/2',
        location: 'Berlin, Germany',
        remote: 'remote',
        region: 'EU',
        role_tags: ['backend', 'postgres'],
        seniority: 'staff',
        posted_at: null,
        status: 'open',
        status_checked_at: '2026-12-20T00:00:00Z',
      },
    ],
  };

  const built = buildDirection({
    description: 'Senior backend engineer, Go and Postgres, distributed systems',
    pool,
    aboutMe: EMPTY_ABOUT_ME,
    trackedMoves: [],
    keptIds: new Set(),
    droppedIds: new Set(),
    now: new Date('2026-12-31T00:00:00Z'),
  });

  const listings = built.activeMoves.filter(m => m.kind === 'listing');
  assert.equal(listings[0]?.id, 'fresh-1');
  const stale = listings.find(m => m.id === 'old-1');
  assert.ok(stale && stale.likelyStale);
  assert.ok(listings.indexOf(stale) > 0);

  const sameOrg = built.flaggedMoves.find(m => m.id === 'beta-2');
  assert.ok(sameOrg, 'second move at Beta Systems must be flagged');
  assert.match(sameOrg.flagReason ?? '', /Needs your decision: second active move at Beta Systems/);
  assert.equal(postedLabel(sameOrg.postedAt), 'Posted: Unknown');

  const kept = buildDirection({
    description: 'Senior backend engineer, Go and Postgres, distributed systems',
    pool,
    aboutMe: EMPTY_ABOUT_ME,
    trackedMoves: [],
    keptIds: new Set(['beta-2']),
    droppedIds: new Set(),
    now: new Date('2026-12-31T00:00:00Z'),
  });
  assert.ok(kept.activeMoves.some(m => m.id === 'beta-2'));
});

test('KD-20: pack fields contain clean plain text with line breaks and no labels or buttons', () => {
  const built = buildDirection({
    description: 'Senior backend engineer, Go and Postgres, distributed systems',
    pool: samplePool(),
    aboutMe: EMPTY_ABOUT_ME,
    trackedMoves: [],
    keptIds: new Set(),
    droppedIds: new Set(),
    now: new Date('2026-12-31T00:00:00Z'),
  });
  const firstListing = built.activeMoves.find(m => m.kind === 'listing');
  assert.ok(firstListing);
  const pack = buildDirectionPack('Senior backend engineer, Go and Postgres, distributed systems', firstListing);
  assert.ok(pack.fields.length >= 3);
  for (const field of pack.fields) {
    assert.ok(field.text.includes('\n'), `field ${field.id} should keep line breaks`);
    assert.doesNotMatch(field.text, /Copy |Approve pack|Review and approve/);
  }
});

test('KD-23 & KD-24: no invented catalog ships without connectors, unconnected types enter alternatives, and connectors plug in cleanly', () => {
  const pool = samplePool();
  const base = buildDirection({
    description: 'Senior backend engineer, Go and Postgres, distributed systems',
    pool,
    aboutMe: EMPTY_ABOUT_ME,
    trackedMoves: [],
    keptIds: new Set(),
    droppedIds: new Set(),
    now: new Date('2026-12-31T00:00:00Z'),
  });
  const presentKinds = new Set(base.activeMoves.map(m => m.kind));
  assert.deepEqual([...presentKinds].sort(), ['listing', 'skill']);
  assert.equal(base.activeMoves.some(m => m.source.startsWith('bundled-')), false);
  assert.ok(base.alternatives.some(m => m.kind === 'skill'));
  assert.ok(base.alternatives.some(m => m.kind === 'study'));

  const unconnectedKinds: ReadonlyArray<DestinationKind> = ['project', 'collaboration', 'person'];
  for (const unconnected of unconnectedKinds) {
    const actor = createActor(directionMachine).start();
    actor.send({ type: 'DESCRIBE', text: 'Senior backend engineer, Go and Postgres' });
    actor.send({ type: 'POINTED', destinations: base.activeMoves.length, marketUsable: base.marketUsable, moves: base.activeMoves });
    actor.send({ type: 'SHOW_TYPE', kind: unconnected });
    assert.equal(stateKeyOf(actor.getSnapshot().value), 'alternatives', `unconnected ${unconnected} should enter alternatives`);
    actor.send({ type: 'SHOW_TYPE', kind: 'listing' });
    assert.equal(stateKeyOf(actor.getSnapshot().value), 'results', 'listing still works');
    actor.stop();
  }

  for (const emptyKind of ['listing', 'skill'] as const) {
    const partial = buildDirection({
      description: 'Senior backend engineer, Go and Postgres, distributed systems',
      pool,
      aboutMe: EMPTY_ABOUT_ME,
      trackedMoves: [],
      keptIds: new Set(),
      droppedIds: new Set(),
      emptyKinds: new Set<DestinationKind>([emptyKind]),
      now: new Date('2026-12-31T00:00:00Z'),
    });
    const actor = createActor(directionMachine).start();
    actor.send({ type: 'DESCRIBE', text: 'Senior backend engineer, Go and Postgres' });
    actor.send({ type: 'POINTED', destinations: partial.activeMoves.length, marketUsable: partial.marketUsable, moves: partial.activeMoves });
    actor.send({ type: 'SHOW_TYPE', kind: emptyKind });
    assert.equal(stateKeyOf(actor.getSnapshot().value), 'alternatives', `empty ${emptyKind} should enter alternatives`);
    const otherKind = emptyKind === 'listing' ? 'skill' : 'listing';
    actor.send({ type: 'SHOW_TYPE', kind: otherKind });
    assert.equal(stateKeyOf(actor.getSnapshot().value), 'results', `other type ${otherKind} still works`);
    actor.stop();
  }

  const withFixtureCatalog = buildDirection({
    description: 'Senior backend engineer, Go and Postgres, distributed systems',
    pool,
    aboutMe: EMPTY_ABOUT_ME,
    trackedMoves: [],
    keptIds: new Set(),
    droppedIds: new Set(),
    connectors: [createFixtureCatalogConnector('2026-12-30')],
    now: new Date('2026-12-31T00:00:00Z'),
  });
  const connectedKinds = new Set(withFixtureCatalog.activeMoves.map(m => m.kind));
  for (const kind of DESTINATION_KINDS) {
    assert.ok(connectedKinds.has(kind), `missing fixture-connected kind ${kind}`);
  }

  const projectConnector: Connector = {
    id: 'ext-projects',
    name: 'Community Projects',
    kind: 'source',
    capabilities: ['pointing'],
    destinationKinds: ['project'],
    asOf: '2026-12-30',
    reads: ['public'],
    writes: 'none',
    fetchMoves: () => ({
      ok: true,
      asOf: '2026-12-30',
      data: [{
        id: 'conn:proj-1',
        kind: 'project',
        title: 'Connector distributed cache project',
        source: 'Community Projects',
        postedAt: '2026-12-28',
        checkedAt: '2026-12-30',
        reason: 'Matches Go and storage direction.',
        organisation: 'Cache Guild',
        url: 'https://example.com/cache',
      }],
    }),
  };
  const brokenConnector: Connector = {
    id: 'ext-broken',
    name: 'Down Source',
    kind: 'source',
    capabilities: ['pointing'],
    destinationKinds: ['study'],
    asOf: '2026-12-30',
    reads: ['public'],
    writes: 'none',
    fetchMoves: () => ({ ok: false, unavailable: true, reason: 'timeout' }),
  };

  const withConnector = buildDirection({
    description: 'Senior backend engineer, Go and Postgres, distributed systems',
    pool,
    aboutMe: EMPTY_ABOUT_ME,
    trackedMoves: [],
    keptIds: new Set(),
    droppedIds: new Set(),
    connectors: [projectConnector, brokenConnector],
    now: new Date('2026-12-31T00:00:00Z'),
  });
  assert.ok(withConnector.activeMoves.some(m => m.id === 'conn:proj-1'));
  assert.equal(withConnector.connectorFailures.length, 1);
  assert.equal(withConnector.connectorFailures[0]?.connectorName, 'Down Source');

  const reg = createConnectorRegistry([]);
  reg.register({ ...projectConnector, writes: 'submit' as never });
  assert.equal(reg.list().length, 0);
});

test('KD-21: local tracking writes nothing until opt-in, exports JSON, and deletes cleanly', () => {
  const map = new Map<string, string>();
  const mockStorage: Storage = {
    get length() { return map.size; },
    clear() { map.clear(); },
    getItem(k: string) { return map.get(k) ?? null; },
    key(i: number) { return [...map.keys()][i] ?? null; },
    removeItem(k: string) { map.delete(k); },
    setItem(k: string, v: string) { map.set(k, v); },
  };
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: mockStorage });

  assert.equal(isTrackingOptedIn(), false);
  assert.deepEqual(readTrackedMoves(), []);
  saveTrackedMove({
    id: 'm1',
    kind: 'listing',
    title: 'Backend Engineer',
    organisation: 'Org',
    url: 'https://example.com',
    outcome: 'moved',
    recordedBy: 'personWord',
    updatedAt: '2026-12-31T00:00:00Z',
  });
  assert.equal(map.size, 0);

  enableTracking();
  assert.equal(isTrackingOptedIn(), true);
  saveTrackedMove({
    id: 'm1',
    kind: 'listing',
    title: 'Backend Engineer',
    organisation: 'Org',
    url: 'https://example.com',
    outcome: 'moved',
    recordedBy: 'personWord',
    updatedAt: '2026-12-31T00:00:00Z',
  });
  const saved = readTrackedMoves();
  assert.equal(saved.length, 1);
  const parsed = JSON.parse(exportTrackedJson(saved)) as { records: Array<{ id: string }> };
  assert.equal(parsed.records[0]?.id, 'm1');

  deleteTrackedRecords();
  assert.equal(isTrackingOptedIn(), false);
  assert.equal(map.size, 0);
  assert.deepEqual(readTrackedMoves(), []);
});

test('invented sample catalog stays in test fixtures only, stale pool says stale data plainly, and zero-result search enters alternatives', () => {
  assert.equal(BUNDLED_CATALOG.length, 11);
  const catalogSource = readFileSync(here('../src/direction-catalog.ts'), 'utf8');
  assert.doesNotMatch(catalogSource, /BUNDLED_CATALOG|bundled-projects|bundled-collaborations|bundled-study|bundled-people|Open Storage Collective/);
  assert.doesNotMatch(catalogSource, /checkedAt\s*:/);
  assert.doesNotMatch(catalogSource, /2026-11-19T19:42:26Z/);
  assert.equal(
    UNCHECKED_POINTING,
    'Not checked: no source connected for projects, collaborations or people. Study paths and skills come from your own words.',
  );

  const dist = here('../dist');
  assert.ok(existsSync(dist), 'dist must exist');
  const shipped = walk(dist).filter(f => /\.(js|html)$/.test(f));
  const forbiddenSample = [
    /Open Storage Collective/,
    /Open Web Standards Guild/,
    /Open Eval Working Group/,
    /Reliability Notes Group/,
    /Nordic Builders Circle/,
    /bundled-projects/,
    /bundled-collaborations/,
    /bundled-study/,
    /bundled-people/,
  ];
  for (const file of shipped) {
    const body = readFileSync(file, 'utf8');
    for (const pattern of forbiddenSample) {
      assert.doesNotMatch(body, pattern, `${file} leaked invented catalog data ${pattern}`);
    }
  }

  const freshDate = '2026-12-29T10:00:00Z';
  const freshPool: PublicPool = { ...samplePool(), checkedRange: { from: freshDate, to: freshDate } };
  const freshBuilt = buildDirection({
    description: 'Senior backend engineer, Go and Postgres, distributed systems',
    pool: freshPool,
    aboutMe: EMPTY_ABOUT_ME,
    trackedMoves: [],
    keptIds: new Set(),
    droppedIds: new Set(),
    now: new Date('2026-12-31T00:00:00Z'),
  });
  assert.equal(freshBuilt.poolStaleWarning, null);
  for (const move of freshBuilt.activeMoves.filter(m => m.source === 'browser-derived')) {
    assert.equal(move.checkedAt, freshDate);
  }

  const staleDate = '2026-12-01T10:00:00Z';
  const stalePool: PublicPool = { ...samplePool(), checkedRange: { from: staleDate, to: staleDate } };
  const staleBuilt = buildDirection({
    description: 'Senior backend engineer, Go and Postgres, distributed systems',
    pool: stalePool,
    aboutMe: EMPTY_ABOUT_ME,
    trackedMoves: [],
    keptIds: new Set(),
    droppedIds: new Set(),
    now: new Date('2026-12-31T00:00:00Z'),
  });
  assert.ok(staleBuilt.poolStaleWarning && staleBuilt.poolStaleWarning.includes('Stale data'));
  assert.ok(staleBuilt.poolStaleWarning.includes('Check each one is still open before you act.'));
  assert.equal(staleBuilt.poolStaleWarning.includes('before you apply'), false);
  const rangedWarning = formatPoolStaleWarning(
    { ...stalePool, checkedRange: { from: '2026-11-19T19:42:26Z', to: '2026-11-19T19:42:26Z' } },
    [
      { id: 'x1', postedAt: '2026-08-18' },
      { id: 'x3', postedAt: '2026-09-05' },
      { id: 'x2', postedAt: '2026-11-18' },
    ],
    new Date('2026-12-31T20:00:00Z'),
  );
  assert.equal(
    rangedWarning,
    'Stale data: last checked 19 Nov 2026 (42 days ago). Postings dated 18 Aug 2026 to 18 Nov 2026. Check each one is still open before you act.',
  );
  const singleDateWarning = formatPoolStaleWarning(
    { ...stalePool, checkedRange: { from: '2026-11-19T19:42:26Z', to: '2026-11-19T19:42:26Z' } },
    [{ id: 'x1', postedAt: '2026-11-18' }],
    new Date('2026-12-31T20:00:00Z'),
  );
  assert.equal(
    singleDateWarning,
    'Stale data: last checked 19 Nov 2026 (42 days ago). Posting dated 18 Nov 2026. Check each one is still open before you act.',
  );
  const noDateWarning = formatPoolStaleWarning(
    { ...stalePool, checkedRange: { from: '2026-11-19T19:42:26Z', to: '2026-11-19T19:42:26Z' } },
    [{ id: 'skill:1', postedAt: null }],
    new Date('2026-12-31T20:00:00Z'),
  );
  assert.equal(
    noDateWarning,
    'Stale data: last checked 19 Nov 2026 (42 days ago). Check each one is still open before you act.',
  );
  assert.equal(formatDateShort('2026-11-19T19:42:26Z'), '19 Nov 2026');
  assert.equal(formatDateShort('2026-11-16'), '16 Nov 2026');
  assert.equal(postedLabel('2026-11-14'), 'Posted: 14 Nov 2026');
  assert.ok(STALE_DAYS > 0);
  for (const move of staleBuilt.activeMoves.filter(m => m.source === 'browser-derived')) {
    assert.equal(move.checkedAt, staleDate);
  }

  const firstListing = staleBuilt.activeMoves.find(m => m.kind === 'listing');
  assert.ok(firstListing && firstListing.fitPoints.length > 0);
  assert.equal(firstListing.fitPoints.some(p => p.includes('Review your CV emphasis')), false);

  const pastedNoOverlap = parsePastedMove('https://example.com/opportunity', 'listing', staleDate);
  assert.ok(pastedNoOverlap);
  const withPasted = buildDirection({
    description: 'Senior backend engineer, Go and Postgres, distributed systems',
    pool: freshPool,
    aboutMe: EMPTY_ABOUT_ME,
    trackedMoves: [],
    keptIds: new Set(),
    droppedIds: new Set(),
    pastedMoves: [pastedNoOverlap],
    now: new Date('2026-12-31T00:00:00Z'),
  });
  const pastedMove = withPasted.activeMoves.find(m => m.id === pastedNoOverlap.id);
  assert.ok(pastedMove);
  assert.deepEqual(pastedMove.fitPoints, []);

  const noMatch = buildDirection({
    description: 'Registered nurse with 8 years in intensive care',
    pool: freshPool,
    aboutMe: EMPTY_ABOUT_ME,
    trackedMoves: [],
    keptIds: new Set(),
    droppedIds: new Set(),
    now: new Date('2026-12-31T00:00:00Z'),
  });
  assert.equal(noMatch.error, null);
  assert.equal(noMatch.marketUsable, false);
  assert.ok(noMatch.alternatives.some(m => m.kind === 'skill'));
  assert.ok(noMatch.alternatives.some(m => m.kind === 'study'));
  for (const alt of noMatch.alternatives) {
    assert.deepEqual(alt.fitPoints, []);
  }
});
