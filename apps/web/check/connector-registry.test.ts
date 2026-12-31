import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createActor } from 'xstate';
import {
  EMPTY_REGISTRY,
  UNCHECKED_PACK,
  UNCHECKED_POINTING,
  UNCHECKED_RESEARCH,
  UNCHECKED_SALARY,
  UNCHECKED_SCREENING,
  UNCHECKED_WATCHING,
  addConnector,
  connectorMay,
  createRegistry,
  readConnector,
  removeConnector,
  requestBody,
  uncheckedFor,
  type Connector,
} from '../src/connector-registry.ts';
import {
  DESTINATION_KINDS,
  createDirectionMachine,
  directionMachine,
  type DestinationKind,
  type Move,
} from '../src/direction-machine.ts';
import { pointWithoutConnectors } from '../src/direction-local.ts';
import type { PublicPool, PublicRow } from '../../../packages/core/src/index.ts';

const research: Connector = {
  id: 'research-1',
  kind: 'research',
  transport: 'mcp',
  capabilities: ['researching'],
  destinationKinds: ['listing'],
  asOf: '2026-12-31',
  reads: ['organisation'],
  writes: [],
};

const source: Connector = {
  id: 'source-1',
  kind: 'source',
  transport: 'webmcp',
  capabilities: ['pointing'],
  destinationKinds: ['project'],
  asOf: '2026-12-31',
  reads: [],
  writes: [],
};

const moveOf = (kind: DestinationKind, id = `${kind}-1`): Move => {
  const base = {
    id,
    title: `${kind} move`,
    source: 'local',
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

const row = (id: string): PublicRow => ({
  id,
  source: 'bundled',
  company: 'Northwind',
  title: 'Backend engineer',
  url: 'https://jobs.example.com/1',
  location: null,
  remote: 'remote',
  region: 'remote-anywhere',
  role_tags: ['backend'],
  seniority: 'senior',
  posted_at: '2026-11-22',
  status: 'open',
  status_checked_at: '2026-12-30',
});

const pool = (rows: ReadonlyArray<PublicRow>, to = '2026-12-30'): PublicPool => ({
  version: '1',
  checkedRange: { from: '2026-12-01', to },
  rows,
});

const walk = (kind: DestinationKind, machine = directionMachine) => {
  const actor = createActor(machine).start();
  actor.send({ type: 'DESCRIBE', text: 'backend systems' });
  actor.send({
    type: 'POINTED',
    destinations: DESTINATION_KINDS.length,
    marketUsable: true,
    moves: DESTINATION_KINDS.map(item => moveOf(item)),
  });
  actor.send({ type: 'PICK', id: `${kind}-1`, kind });
  actor.send({ type: 'SCREEN_PASS' });
  actor.send({ type: 'PREPARE' });
  actor.send({ type: 'RESEARCHED', unchecked: [] });
  actor.send({ type: 'DRAFTED' });
  actor.send({ type: 'HE_REVIEWS' });
  actor.send({ type: 'HE_APPROVES' });
  actor.send({ type: 'HE_MOVED', record: 'personWord' });
  actor.send({ type: 'CONFIRMATION_SEEN' });
  return actor;
};

test('the default registry is empty and nothing is connected until a connector is added', () => {
  assert.deepEqual(createRegistry(), EMPTY_REGISTRY);
  assert.equal(createRegistry().connectors.length, 0);
  const added = addConnector(EMPTY_REGISTRY, research);
  assert.equal(added.connectors.length, 1);
  assert.equal(added.connectors[0]?.id, 'research-1');
  assert.equal(removeConnector(added, 'research-1').connectors.length, 0);
  assert.equal(EMPTY_REGISTRY.connectors.length, 0);
});

test('MCP and WebMCP connectors keep writes empty and cannot submit, send, pay or sign', () => {
  assert.equal(research.transport, 'mcp');
  assert.equal(source.transport, 'webmcp');
  assert.deepEqual(research.writes, []);
  assert.equal(connectorMay('prepare'), true);
  assert.equal(connectorMay('submit'), false);
  assert.equal(connectorMay('send'), false);
  assert.equal(connectorMay('pay'), false);
  assert.equal(connectorMay('sign'), false);
});

test('addConnector refuses a connector with missing or non-empty writes', () => {
  const writing = { ...research, id: 'research-write', writes: ['send'] } as unknown as Connector;
  const missing = { ...research, id: 'research-missing' } as unknown as Connector;
  delete (missing as { writes?: unknown }).writes;
  assert.equal(addConnector(EMPTY_REGISTRY, writing).connectors.length, 0);
  assert.equal(addConnector(EMPTY_REGISTRY, missing).connectors.length, 0);
  assert.equal(addConnector(EMPTY_REGISTRY, research).connectors.length, 1);
});

test('no request carries the person input unless that connector is connected and the person chose to send it', () => {
  assert.deepEqual(requestBody(EMPTY_REGISTRY, 'research-1', 'my own words', true), { status: 'skipped' });
  const connected = addConnector(EMPTY_REGISTRY, research);
  assert.deepEqual(requestBody(connected, 'research-1', 'my own words', false), { status: 'ready', body: { connectorId: 'research-1' } });
  assert.deepEqual(requestBody(connected, 'research-1', 'my own words', true), {
    status: 'ready',
    body: { connectorId: 'research-1', personInput: 'my own words' },
  });
  assert.equal(JSON.stringify(requestBody(connected, 'research-1', 'my own words', false)).includes('my own words'), false);
  assert.deepEqual(readConnector(connected, 'research-1', 'my own words', false, false), {
    status: 'unavailable',
    reason: 'source unavailable',
  });
});

test('an empty registry names what each connector state could not check', () => {
  assert.deepEqual(uncheckedFor('pointing', EMPTY_REGISTRY), [UNCHECKED_POINTING, UNCHECKED_SALARY]);
  assert.deepEqual(uncheckedFor('screening', EMPTY_REGISTRY), [UNCHECKED_SCREENING]);
  assert.deepEqual(uncheckedFor('researching', EMPTY_REGISTRY), [UNCHECKED_RESEARCH, UNCHECKED_SALARY]);
  assert.deepEqual(uncheckedFor('pack', EMPTY_REGISTRY), [UNCHECKED_PACK]);
  assert.deepEqual(uncheckedFor('watching', EMPTY_REGISTRY), [UNCHECKED_WATCHING]);
  const withResearch = addConnector(EMPTY_REGISTRY, research);
  assert.deepEqual(uncheckedFor('researching', withResearch), []);
  assert.deepEqual(uncheckedFor('pointing', withResearch), [UNCHECKED_POINTING, UNCHECKED_SALARY]);
  assert.equal(
    UNCHECKED_POINTING,
    'Not checked: no source connected for projects, collaborations or people. Study paths and skills come from your own words.',
  );
  const withProjects = addConnector(EMPTY_REGISTRY, source);
  assert.deepEqual(uncheckedFor('pointing', withProjects), [
    'Not checked: no source connected for collaborations or people. Study paths and skills come from your own words.',
  ]);
});

test('the empty-default direction flow fills unchecked from machine context for every connector state', () => {
  const actor = createActor(directionMachine).start();
  actor.send({ type: 'DESCRIBE', text: 'backend systems' });
  assert.deepEqual(actor.getSnapshot().context.unchecked, [UNCHECKED_POINTING, UNCHECKED_SALARY]);
  actor.send({
    type: 'POINTED',
    destinations: 6,
    marketUsable: true,
    moves: DESTINATION_KINDS.map(kind => moveOf(kind)),
  });
  assert.equal(actor.getSnapshot().value, 'results');
  assert.deepEqual(actor.getSnapshot().context.unchecked, [UNCHECKED_POINTING, UNCHECKED_SALARY]);
  actor.send({ type: 'PICK', id: 'listing-1', kind: 'listing' });
  assert.deepEqual(actor.getSnapshot().context.unchecked, [UNCHECKED_SCREENING]);
  actor.send({ type: 'SCREEN_PASS' });
  actor.send({ type: 'PREPARE' });
  assert.deepEqual(actor.getSnapshot().context.unchecked, [UNCHECKED_RESEARCH, UNCHECKED_SALARY]);
  actor.send({ type: 'RESEARCHED', unchecked: [] });
  assert.ok(actor.getSnapshot().context.unchecked.includes(UNCHECKED_RESEARCH));
  actor.send({ type: 'DRAFTED' });
  assert.deepEqual(actor.getSnapshot().context.unchecked, [UNCHECKED_PACK]);
  actor.send({ type: 'HE_REVIEWS' });
  actor.send({ type: 'HE_APPROVES' });
  actor.send({ type: 'HE_MOVED', record: 'personWord' });
  actor.send({ type: 'CONFIRMATION_SEEN' });
  assert.equal(actor.getSnapshot().value, 'watching');
  assert.deepEqual(actor.getSnapshot().context.unchecked, [UNCHECKED_WATCHING]);
});

test('each of the six move types completes with no connector connected', () => {
  for (const kind of DESTINATION_KINDS) {
    const actor = walk(kind);
    assert.equal(actor.getSnapshot().value, 'watching');
    assert.equal(actor.getSnapshot().context.kind, kind);
    assert.equal(actor.getSnapshot().context.registry.connectors.length, 0);
  }
});

test('pointing without connectors uses bundled listings and falls back to skill and study from the person words', () => {
  const now = new Date('2026-12-31T00:00:00Z');
  const local = DESTINATION_KINDS.filter(kind => kind !== 'listing').map(kind => moveOf(kind));
  const pointed = pointWithoutConnectors({
    description: 'backend systems',
    pool: pool([row('listing-1')]),
    local,
    now,
  });
  assert.equal(pointed.marketUsable, true);
  for (const kind of DESTINATION_KINDS) assert.ok(pointed.moves.some(move => move.kind === kind));
  const empty = pointWithoutConnectors({ description: 'backend systems', pool: pool([]), now });
  assert.equal(empty.marketUsable, false);
  assert.ok(empty.moves.some(move => move.kind === 'skill'));
  assert.ok(empty.moves.some(move => move.kind === 'study'));
  const stale = pointWithoutConnectors({
    description: 'backend systems',
    pool: pool([row('listing-1')], '2026-12-01'),
    now,
  });
  assert.equal(stale.marketUsable, false);
  assert.ok(stale.moves.length > 0);
});

test('a connected research source clears the researching unchecked lines', () => {
  const machine = createDirectionMachine(addConnector(EMPTY_REGISTRY, research));
  const actor = createActor(machine).start();
  actor.send({ type: 'DESCRIBE', text: 'backend systems' });
  actor.send({
    type: 'POINTED',
    destinations: 1,
    marketUsable: true,
    moves: [moveOf('listing')],
  });
  actor.send({ type: 'PICK', id: 'listing-1', kind: 'listing' });
  actor.send({ type: 'SCREEN_PASS' });
  actor.send({ type: 'PREPARE' });
  assert.deepEqual(actor.getSnapshot().context.unchecked, []);
});
