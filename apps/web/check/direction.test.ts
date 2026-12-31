import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createActor } from 'xstate';
import { parsePool, type PublicPool } from '../../../packages/core/src/index.ts';
import { createConnectorRegistry } from '../src/connectors.ts';
import {
  buildDirectionPlan,
  buildMovePack,
  isLikelyStalePosted,
  KIND_META,
  postedDateText,
} from '../src/direction-data.ts';
import {
  DESTINATION_KINDS,
  directionMachine,
  serializeDirectionState,
  type DestinationKind,
} from '../src/direction-machine.ts';
import {
  ABOUT_ME_KEY,
  deleteLocalRecords,
  EMPTY_ABOUT_ME,
  isLocalSaveOptedIn,
  loadLocalRecords,
  OPT_IN_KEY,
  RECORDS_KEY,
  saveLocalRecords,
  serializeLocalExport,
  setLocalSaveOptIn,
  type TrackedMoveRecord,
} from '../src/local-store.ts';

const here = (p: string) => fileURLToPath(new URL(p, import.meta.url));
const samplePool: PublicPool = parsePool(
  JSON.parse(readFileSync(here('../../../packages/core/fixtures/pool.sample.json'), 'utf8')),
)._unsafeUnwrap();

const DESCRIPTION = 'Senior backend engineer, Go and Postgres, distributed systems';

test('KD-12: approval invariants forbid product submit, require personWord/destinationConfirmation, and clear on edit', () => {
  const actor = createActor(directionMachine).start();
  actor.send({ type: 'DESCRIBE', text: DESCRIPTION });
  actor.send({ type: 'POINTED', destinations: 1, marketUsable: true, moves: [] });
  actor.send({ type: 'PICK', id: 'l1', kind: 'listing' });
  actor.send({ type: 'SCREEN_PASS' });
  assert.equal(serializeDirectionState(actor.getSnapshot().value), 'destinationOpen.listing');
  actor.send({ type: 'PREPARE' });
  actor.send({ type: 'RESEARCHED', unchecked: ['finances'] });
  actor.send({ type: 'DRAFTED' });
  actor.send({ type: 'HE_REVIEWS' });
  actor.send({ type: 'HE_APPROVES' });
  assert.equal(serializeDirectionState(actor.getSnapshot().value), 'approved');
  assert.equal(actor.getSnapshot().context.approvedVersion, 0);

  // Invalid record value is refused
  assert.equal(actor.getSnapshot().can({ type: 'HE_MOVED', record: 'productAuto' as never }), false);
  // Valid record values are accepted
  assert.equal(actor.getSnapshot().can({ type: 'HE_MOVED', record: 'personWord' }), true);
  assert.equal(actor.getSnapshot().can({ type: 'HE_MOVED', record: 'destinationConfirmation' }), true);

  // Editing after approval clears approvedVersion and bumps version
  actor.send({ type: 'HE_CHANGES' });
  assert.equal(serializeDirectionState(actor.getSnapshot().value), 'packPreview');
  assert.equal(actor.getSnapshot().context.approvedVersion, null);
  assert.equal(actor.getSnapshot().context.version, 1);

  // Re-approve and move with personWord
  actor.send({ type: 'HE_REVIEWS' });
  actor.send({ type: 'HE_APPROVES' });
  assert.equal(actor.getSnapshot().context.approvedVersion, 1);
  actor.send({ type: 'HE_MOVED', record: 'personWord' });
  assert.equal(serializeDirectionState(actor.getSnapshot().value), 'moved');
  assert.equal(actor.getSnapshot().context.record, 'personWord');
  actor.stop();
});

test('KD-23 & KD-24: all six move types work with no connectors, via connector only, and empty type enters alternatives', () => {
  const plan = buildDirectionPlan({
    description: DESCRIPTION,
    pool: samplePool,
    aboutMe: EMPTY_ABOUT_ME,
    trackedRecords: [],
    keptFlaggedIds: new Set(),
    droppedFlaggedIds: new Set(),
    now: new Date('2026-12-31T12:00:00Z'),
  });
  for (const kind of DESTINATION_KINDS) {
    assert.ok(plan.moves.some(m => m.kind === kind), `missing default kind ${kind}`);
  }

  // Opening each kind enters its exact destinationOpen.<kind> substate
  for (const kind of DESTINATION_KINDS) {
    const actor = createActor(directionMachine).start();
    actor.send({ type: 'DESCRIBE', text: DESCRIPTION });
    actor.send({ type: 'POINTED', destinations: plan.moves.length, marketUsable: true, moves: plan.moves });
    const move = plan.moves.find(m => m.kind === kind)!;
    actor.send({ type: 'PICK', id: move.id, kind });
    actor.send({ type: 'SCREEN_PASS' });
    assert.equal(serializeDirectionState(actor.getSnapshot().value), `destinationOpen.${kind}`);
    actor.stop();
  }

  // For each of the 6 types, when disabled with no connector, SHOW_TYPE enters alternatives while other types still work
  for (const emptyKind of DESTINATION_KINDS) {
    const partial = buildDirectionPlan({
      description: DESCRIPTION,
      pool: samplePool,
      aboutMe: EMPTY_ABOUT_ME,
      trackedRecords: [],
      keptFlaggedIds: new Set(),
      droppedFlaggedIds: new Set(),
      disabledBundledKinds: new Set<DestinationKind>([emptyKind]),
      now: new Date('2026-12-31T12:00:00Z'),
    });
    assert.equal(partial.moves.some(m => m.kind === emptyKind), false, `${emptyKind} should be empty`);
    const actor = createActor(directionMachine).start();
    actor.send({ type: 'DESCRIBE', text: DESCRIPTION });
    actor.send({ type: 'POINTED', destinations: partial.moves.length, marketUsable: true, moves: partial.moves });
    actor.send({ type: 'SHOW_TYPE', kind: emptyKind });
    assert.equal(serializeDirectionState(actor.getSnapshot().value), 'alternatives', `expected alternatives for ${emptyKind}`);
    const otherKind = DESTINATION_KINDS.find(k => k !== emptyKind)!;
    actor.send({ type: 'SHOW_TYPE', kind: otherKind });
    assert.equal(serializeDirectionState(actor.getSnapshot().value), 'results', `expected results for ${otherKind}`);
    actor.stop();
  }

  // Connector-only type works and unavailable connector is named
  const registry = createConnectorRegistry([
    {
      id: 'ext-projects',
      label: 'OSS Board',
      kind: 'source',
      capabilities: ['pointing'],
      destinationKinds: ['project'],
      asOf: '2026-12-30',
      reads: [],
      writes: 'none',
      fetchMoves: () => ({
        status: 'ok',
        asOf: '2026-12-30',
        data: [{
          id: 'conn:proj-1',
          kind: 'project',
          title: 'Distributed KV Store',
          organisation: 'KV Org',
          url: 'https://example.com/kv',
          source: 'ext-projects',
          postedAt: '2026-12-20',
          checkedAt: '2026-12-30',
          reason: 'Connector project matching Go work.',
        }],
      }),
    },
    {
      id: 'broken-research',
      label: 'Filings Feed',
      kind: 'research',
      capabilities: ['pointing', 'researching'],
      destinationKinds: ['listing'],
      asOf: '2026-12-30',
      reads: [],
      writes: 'none',
      fetchMoves: () => ({ status: 'unavailable', reason: 'timeout' }),
      research: () => ({ status: 'unavailable', reason: 'timeout' }),
    },
  ]);
  const withConn = buildDirectionPlan({
    description: DESCRIPTION,
    pool: samplePool,
    aboutMe: EMPTY_ABOUT_ME,
    trackedRecords: [],
    keptFlaggedIds: new Set(),
    droppedFlaggedIds: new Set(),
    disabledBundledKinds: new Set<DestinationKind>(['project']),
    registry,
    now: new Date('2026-12-31T12:00:00Z'),
  });
  assert.ok(withConn.moves.some(m => m.id === 'conn:proj-1' && m.kind === 'project'));
  assert.equal(withConn.unavailableConnectors.length, 1);
  assert.equal(withConn.unavailableConnectors[0]!.label, 'Filings Feed');
});

test('KD-10, KD-16 & KD-25: missing posted date shows Posted: Unknown and stale moves rank below fresher moves', () => {
  assert.equal(postedDateText(null), 'Posted: Unknown');
  assert.equal(postedDateText('2026-11-14'), 'Posted: 14 Nov 2026');
  const now = new Date('2026-12-31T12:00:00Z');
  assert.equal(isLikelyStalePosted('2026-08-01', '2026-11-19T19:42:26Z', now), true);
  assert.equal(isLikelyStalePosted('2026-11-16', '2026-11-19T19:42:26Z', now), false);

  const syntheticPool: PublicPool = {
    version: 'test',
    checkedRange: { from: '2026-12-30T00:00:00Z', to: '2026-12-30T00:00:00Z' },
    rows: [
      {
        id: 'old-1',
        source: 'greenhouse',
        company: 'OldCo',
        title: 'Senior Backend Engineer, Go and Postgres',
        summary: 'Backend systems in Go and Postgres.',
        url: 'https://jobs.example.com/old',
        location: 'Remote',
        remote: 'remote',
        region: 'remote-anywhere',
        role_tags: ['backend'],
        seniority: 'senior',
        posted_at: '2026-07-01',
        status: 'open',
        status_checked_at: '2026-12-30T00:00:00Z',
      },
      {
        id: 'fresh-1',
        source: 'greenhouse',
        company: 'FreshCo',
        title: 'Senior Backend Engineer, Go and Postgres',
        summary: 'Backend systems in Go and Postgres.',
        url: 'https://jobs.example.com/fresh',
        location: 'Remote',
        remote: 'remote',
        region: 'remote-anywhere',
        role_tags: ['backend'],
        seniority: 'senior',
        posted_at: '2026-12-20',
        status: 'open',
        status_checked_at: '2026-12-30T00:00:00Z',
      },
      {
        id: 'unknown-1',
        source: 'greenhouse',
        company: 'NoDateCo',
        title: 'Senior Backend Engineer, Distributed Systems',
        summary: 'Distributed systems engineering.',
        url: 'https://jobs.example.com/nodate',
        location: 'Remote',
        remote: 'remote',
        region: 'remote-anywhere',
        role_tags: ['backend'],
        seniority: 'senior',
        posted_at: null,
        status: 'open',
        status_checked_at: '2026-12-30T00:00:00Z',
      },
    ],
  };

  const plan = buildDirectionPlan({
    description: DESCRIPTION,
    pool: syntheticPool,
    aboutMe: EMPTY_ABOUT_ME,
    trackedRecords: [],
    keptFlaggedIds: new Set(),
    droppedFlaggedIds: new Set(),
    now,
  });
  const listings = plan.moves.filter(m => m.kind === 'listing');
  const freshIdx = listings.findIndex(m => m.id === 'fresh-1');
  const oldIdx = listings.findIndex(m => m.id === 'old-1');
  assert.ok(freshIdx >= 0 && oldIdx >= 0);
  assert.ok(freshIdx < oldIdx, 'fresh listing must rank ahead of likely-stale listing');
  assert.equal(listings[oldIdx]!.likelyStale, true);
  assert.equal(listings[freshIdx]!.likelyStale, false);
  const nodate = listings.find(m => m.id === 'unknown-1');
  assert.ok(nodate);
  assert.equal(postedDateText(nodate!.postedAt), 'Posted: Unknown');
  for (const kind of DESTINATION_KINDS) assert.ok(KIND_META[kind].approvalLead.length > 0);
});

test('KD-17: second move at the same organisation is flagged as Needs your decision until kept', () => {
  const sameOrgPool: PublicPool = {
    version: 'test',
    checkedRange: { from: '2026-12-30T00:00:00Z', to: '2026-12-30T00:00:00Z' },
    rows: [
      {
        id: 'acme-1',
        source: 'greenhouse',
        company: 'Acme Systems',
        title: 'Senior Backend Engineer, Storage',
        url: 'https://jobs.example.com/acme-1',
        location: 'Remote',
        remote: 'remote',
        region: 'remote-anywhere',
        role_tags: ['backend'],
        seniority: 'senior',
        posted_at: '2026-12-22',
        status: 'open',
        status_checked_at: '2026-12-30T00:00:00Z',
      },
      {
        id: 'acme-2',
        source: 'greenhouse',
        company: 'Acme Systems',
        title: 'Staff Backend Engineer, Compute',
        url: 'https://jobs.example.com/acme-2',
        location: 'Remote',
        remote: 'remote',
        region: 'remote-anywhere',
        role_tags: ['backend'],
        seniority: 'staff',
        posted_at: '2026-12-21',
        status: 'open',
        status_checked_at: '2026-12-30T00:00:00Z',
      },
    ],
  };

  const before = buildDirectionPlan({
    description: DESCRIPTION,
    pool: sameOrgPool,
    aboutMe: EMPTY_ABOUT_ME,
    trackedRecords: [],
    keptFlaggedIds: new Set(),
    droppedFlaggedIds: new Set(),
    now: new Date('2026-12-31T12:00:00Z'),
  });
  assert.equal(before.moves.filter(m => m.organisationName === 'Acme Systems').length, 1);
  const flaggedAcme = before.flagged.find(f => f.id === 'acme-2');
  assert.ok(flaggedAcme);
  assert.match(flaggedAcme!.reason, /Needs your decision: second active move at Acme Systems/);

  const afterKeep = buildDirectionPlan({
    description: DESCRIPTION,
    pool: sameOrgPool,
    aboutMe: EMPTY_ABOUT_ME,
    trackedRecords: [],
    keptFlaggedIds: new Set(['acme-2']),
    droppedFlaggedIds: new Set(),
    now: new Date('2026-12-31T12:00:00Z'),
  });
  assert.equal(afterKeep.moves.filter(m => m.organisationName === 'Acme Systems').length, 2);
});

test('KD-20: pack copy fields yield plain text with preserved line breaks and no labels or buttons', () => {
  const plan = buildDirectionPlan({
    description: DESCRIPTION,
    pool: samplePool,
    aboutMe: EMPTY_ABOUT_ME,
    trackedRecords: [],
    keptFlaggedIds: new Set(),
    droppedFlaggedIds: new Set(),
    now: new Date('2026-12-31T12:00:00Z'),
  });
  const listing = plan.moves.find(m => m.kind === 'listing')!;
  const note = 'Line one from my work\nLine two with Postgres details';
  const pack = buildMovePack(listing, DESCRIPTION, note);
  const answers = pack.fields.find(f => f.id === 'answers')!;
  assert.equal(answers.text, note);
  for (const field of pack.fields) {
    assert.ok(field.copyLabel.startsWith('Copy '));
    assert.doesNotMatch(field.text, new RegExp(field.copyLabel));
    assert.doesNotMatch(field.text, /^Lead summary:|^CV emphasis:|^Checklist:/);
  }
});

test('KD-21: opt-in local storage stays empty until opted in, exports JSON, and deletes cleanly', () => {
  const bag = new Map<string, string>();
  const mockStorage: Storage = {
    get length() { return bag.size; },
    clear: () => bag.clear(),
    getItem: k => bag.get(k) ?? null,
    key: i => [...bag.keys()][i] ?? null,
    removeItem: k => { bag.delete(k); },
    setItem: (k, v) => { bag.set(k, v); },
  };
  const orig = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: mockStorage });
  try {
    const rec: TrackedMoveRecord = {
      id: 'm1',
      kind: 'listing',
      title: 'Backend Engineer',
      organisation: 'Acme',
      url: 'https://jobs.example.com/1',
      approvedAt: '2026-12-31T10:00:00Z',
      movedAt: '2026-12-31T10:05:00Z',
      record: 'personWord',
      outcome: 'watching',
    };
    assert.equal(isLocalSaveOptedIn(), false);
    assert.equal(saveLocalRecords([rec]), false);
    assert.equal(bag.size, 0);

    setLocalSaveOptIn(true, [rec], EMPTY_ABOUT_ME);
    assert.equal(isLocalSaveOptedIn(), true);
    assert.equal(bag.get(OPT_IN_KEY), '1');
    assert.equal(loadLocalRecords().length, 1);

    const exported = JSON.parse(serializeLocalExport([rec], EMPTY_ABOUT_ME, true)) as {
      records: TrackedMoveRecord[];
      savedInBrowser: boolean;
    };
    assert.equal(exported.savedInBrowser, true);
    assert.equal(exported.records.length, 1);
    assert.equal(exported.records[0]!.id, 'm1');

    deleteLocalRecords();
    assert.equal(bag.has(OPT_IN_KEY), false);
    assert.equal(bag.has(RECORDS_KEY), false);
    assert.equal(bag.has(ABOUT_ME_KEY), false);
    assert.equal(isLocalSaveOptedIn(), false);
  } finally {
    if (orig) Object.defineProperty(globalThis, 'localStorage', orig);
    else delete (globalThis as { localStorage?: Storage }).localStorage;
  }
});

test('KD-08: source uses no transition-all and no clickable divs', () => {
  const srcDir = here('../src');
  const walk = (dir: string): string[] =>
    readdirSync(dir).flatMap(f => {
      const p = join(dir, f);
      return statSync(p).isDirectory() ? walk(p) : [p];
    });
  for (const file of walk(srcDir).filter(f => f.endsWith('.tsx') || f.endsWith('.css'))) {
    const content = readFileSync(file, 'utf8');
    assert.doesNotMatch(content, /\btransition-all\b|transition:\s*all\b/, file);
    assert.doesNotMatch(content, /<div[^>]*\bonClick=/, file);
  }
});

test('KD-26: dark tokens stay defined in source tokens.json and never leak into shipped dist assets', { skip: !existsSync(here('../dist/index.html')) }, () => {
  const tokens = JSON.parse(readFileSync(here('../src/tokens.json'), 'utf8')) as { dark?: Record<string, string> };
  assert.ok(tokens.dark, 'dark token group must remain defined in tokens.json');
  assert.equal(tokens.dark!['bg'], '#141210');
  assert.equal(tokens.dark!['surface'], '#1d1a17');
  assert.equal(tokens.dark!['text'], '#f1ebe2');
  assert.equal(tokens.dark!['textMuted'], '#b9b0a4');
  assert.equal(tokens.dark!['accent'], '#7fd1bf');
  assert.equal(tokens.dark!['border'], '#6f675c');

  const distDir = here('../dist');
  const walk = (dir: string): string[] =>
    readdirSync(dir).flatMap(f => {
      const p = join(dir, f);
      return statSync(p).isDirectory() ? walk(p) : [p];
    });
  const shipped = walk(distDir).filter(f => /\.(css|html|js)$/.test(f));
  const darkHexes = ['#141210', '#1d1a17', '#f1ebe2', '#b9b0a4', '#7fd1bf', '#6f675c', '#0b1020'];
  for (const file of shipped) {
    const body = readFileSync(file, 'utf8');
    const lower = body.toLowerCase();
    for (const hex of darkHexes) {
      assert.equal(lower.includes(hex), false, `${file} leaked dark token ${hex}`);
    }
    assert.doesNotMatch(body, /prefers-color-scheme:\s*dark/i, file);
    assert.doesNotMatch(body, /light-dark\(/i, file);
    assert.doesNotMatch(body, /color-scheme:\s*dark/i, file);
  }
  const cssFiles = shipped.filter(f => f.endsWith('.css'));
  assert.ok(cssFiles.some(f => /color-scheme:\s*light/i.test(readFileSync(f, 'utf8'))), 'built CSS must declare color-scheme: light');
});
