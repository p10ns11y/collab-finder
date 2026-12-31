import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createActor } from 'xstate';
import {
  UNCHECKED_POINTING,
  UNCHECKED_SALARY,
  UNCHECKED_SCREENING,
} from '../src/connector-registry.ts';
import {
  AUTOMATED_EVENTS,
  DESTINATION_KINDS,
  DIRECTION_EVENTS,
  directionMachine,
  type DestinationKind,
  type DirectionEvent,
  type DirectionEventType,
  type Move,
} from '../src/direction-machine.ts';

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

const ALL_MOVES: ReadonlyArray<Move> = DESTINATION_KINDS.map(kind => moveOf(kind));

const stateKey = (value: unknown): string => {
  if (typeof value === 'string') return value;
  if (value && typeof value === 'object') {
    const entries = Object.entries(value as Record<string, unknown>);
    if (entries.length === 1) {
      const [name, child] = entries[0]!;
      return `${name}.${stateKey(child)}`;
    }
  }
  return String(value);
};

const probe = (type: DirectionEventType, kind: DestinationKind = 'listing'): DirectionEvent => {
  switch (type) {
    case 'DESCRIBE': return { type, text: 'backend systems' };
    case 'POINTED': return { type, destinations: ALL_MOVES.length, marketUsable: true, moves: ALL_MOVES };
    case 'PICK': return { type, id: `${kind}-1`, kind };
    case 'SCREEN_HIDE': return { type, reason: 'cannot lawfully work' };
    case 'SCREEN_FLAG': return { type, reason: 'legality unknown' };
    case 'RESEARCHED': return { type, unchecked: ['company facts'] };
    case 'HE_MOVED': return { type, record: 'personWord' };
    case 'SHOW_TYPE': return { type, kind };
    case 'SCREEN_PASS':
    case 'HE_KEEPS':
    case 'HE_DROPS':
    case 'PREPARE':
    case 'DRAFTED':
    case 'HE_EDITS':
    case 'HE_REVIEWS':
    case 'HE_APPROVES':
    case 'HE_CHANGES':
    case 'HE_SKIPS':
    case 'CONFIRMATION_SEEN':
    case 'NO_CONFIRMATION':
    case 'HE_CONFIRMS':
    case 'DECLINE_SEEN':
    case 'NEXT_STAGE_SEEN':
    case 'NO_REPLY':
    case 'FEEDBACK_RECORDED':
    case 'BACK':
    case 'EDIT':
      return { type };
    default: {
      const exhaustive: never = type;
      return exhaustive;
    }
  }
};

const start = () => createActor(directionMachine).start();

const sendAll = (actor: ReturnType<typeof start>, events: ReadonlyArray<DirectionEvent>) => {
  for (const event of events) actor.send(event);
};

const toApproved = (kind: DestinationKind = 'listing') => {
  const actor = start();
  sendAll(actor, [
    probe('DESCRIBE'),
    probe('POINTED'),
    probe('PICK', kind),
    probe('SCREEN_PASS'),
    probe('PREPARE'),
    probe('RESEARCHED'),
    probe('DRAFTED'),
    probe('HE_REVIEWS'),
    probe('HE_APPROVES'),
  ]);
  return actor;
};

const reachable = () => {
  const seen = new Map<string, ReturnType<typeof start>>();
  const queue: Array<{ actor: ReturnType<typeof start>; key: string }> = [];
  const boot = start();
  seen.set('ask', boot);
  queue.push({ actor: boot, key: 'ask' });
  const consider = (actor: ReturnType<typeof start>) => {
    const snap = actor.getSnapshot();
    const key = `${stateKey(snap.value)}|${snap.context.kind ?? ''}|${snap.context.shown}|${snap.context.moves.map(move => move.kind).join(',')}`;
    if (seen.has(key)) return;
    seen.set(key, actor);
    queue.push({ actor, key });
  };
  while (queue.length > 0) {
    const current = queue.shift()!;
    for (const type of DIRECTION_EVENTS) {
      const kinds = type === 'PICK' || type === 'SHOW_TYPE' ? DESTINATION_KINDS : [undefined];
      for (const kind of kinds) {
        const next = createActor(directionMachine, { snapshot: current.actor.getPersistedSnapshot() }).start();
        const event = kind ? probe(type, kind) : probe(type);
        if (!next.getSnapshot().can(event)) continue;
        next.send(event);
        consider(next);
      }
    }
    if (current.key.startsWith('pointing|')) {
      const alt = createActor(directionMachine, { snapshot: current.actor.getPersistedSnapshot() }).start();
      alt.send({ type: 'POINTED', destinations: 0, marketUsable: false, moves: [moveOf('skill'), moveOf('study')] });
      consider(alt);
      const partial = createActor(directionMachine, { snapshot: current.actor.getPersistedSnapshot() }).start();
      partial.send({ type: 'POINTED', destinations: 1, marketUsable: true, moves: [moveOf('listing')] });
      consider(partial);
    }
    if (current.key.startsWith('results|') || current.key.startsWith('alternatives|')) {
      const empty = createActor(directionMachine, { snapshot: current.actor.getPersistedSnapshot() }).start();
      empty.send({ type: 'SHOW_TYPE', kind: 'skill' });
      consider(empty);
    }
  }
  return seen;
};

test('each destination kind is its own type and opens its destinationOpen substate', () => {
  assert.deepEqual([...DESTINATION_KINDS], ['listing', 'project', 'collaboration', 'study', 'person', 'skill']);
  for (const kind of DESTINATION_KINDS) {
    const actor = start();
    sendAll(actor, [probe('DESCRIBE'), probe('POINTED'), probe('PICK', kind)]);
    assert.equal(actor.getSnapshot().value, 'screening');
    assert.equal(actor.getSnapshot().context.kind, kind);
    actor.send(probe('SCREEN_PASS'));
    assert.equal(stateKey(actor.getSnapshot().value), `destinationOpen.${kind}`);
    const kept = start();
    sendAll(kept, [probe('DESCRIBE'), probe('POINTED'), probe('PICK', kind), probe('SCREEN_FLAG'), probe('HE_KEEPS')]);
    assert.equal(stateKey(kept.getSnapshot().value), `destinationOpen.${kind}`);
  }
});

test('SHOW_TYPE with no moves of that kind enters alternatives and other kinds still open', () => {
  for (const missing of DESTINATION_KINDS) {
    const present = DESTINATION_KINDS.filter(kind => kind !== missing);
    const actor = start();
    actor.send(probe('DESCRIBE'));
    actor.send({
      type: 'POINTED',
      destinations: present.length,
      marketUsable: true,
      moves: present.map(kind => moveOf(kind)),
    });
    assert.equal(actor.getSnapshot().value, 'results');
    actor.send({ type: 'SHOW_TYPE', kind: missing });
    assert.equal(actor.getSnapshot().value, 'alternatives');
    assert.equal(actor.getSnapshot().context.shown, missing);
    assert.ok(actor.getSnapshot().context.moves.some(move => move.kind !== missing));
    const other = present[0]!;
    actor.send({ type: 'SHOW_TYPE', kind: other });
    assert.equal(actor.getSnapshot().value, 'results');
    actor.send(probe('PICK', other));
    actor.send(probe('SCREEN_PASS'));
    assert.equal(stateKey(actor.getSnapshot().value), `destinationOpen.${other}`);
  }
});

test('SCREEN_HIDE and SCREEN_FLAG both land in flagged with a reason', () => {
  const hide = start();
  sendAll(hide, [probe('DESCRIBE'), probe('POINTED'), probe('PICK'), probe('SCREEN_HIDE')]);
  assert.equal(hide.getSnapshot().value, 'flagged');
  assert.equal(hide.getSnapshot().context.flagReason, 'cannot lawfully work');
  const flag = start();
  sendAll(flag, [probe('DESCRIBE'), probe('POINTED'), probe('PICK'), probe('SCREEN_FLAG')]);
  assert.equal(flag.getSnapshot().value, 'flagged');
  assert.equal(flag.getSnapshot().context.flagReason, 'legality unknown');
  assert.equal(Object.keys(directionMachine.config.states ?? {}).includes('hidden'), false);
});

test('only HE_APPROVES reaches approved and only a recorded HE_MOVED reaches moved', () => {
  const actor = toApproved();
  assert.equal(actor.getSnapshot().value, 'approved');
  assert.equal(actor.getSnapshot().context.approvedVersion, actor.getSnapshot().context.version);
  actor.send({ type: 'HE_MOVED', record: 'personWord' });
  assert.equal(actor.getSnapshot().value, 'moved');
  assert.equal(actor.getSnapshot().context.record, 'personWord');
  const confirmed = toApproved();
  confirmed.send({ type: 'HE_MOVED', record: 'destinationConfirmation' });
  assert.equal(confirmed.getSnapshot().value, 'moved');
  assert.equal(confirmed.getSnapshot().context.record, 'destinationConfirmation');
});

test('automated events cannot reach approved or moved', () => {
  const spots = reachable();
  const names = [...spots.keys()].map(key => key.split('|')[0]!);
  assert.ok(names.includes('awaitingApproval'));
  assert.ok(names.includes('approved'));
  for (const kind of DESTINATION_KINDS) assert.ok(names.includes(`destinationOpen.${kind}`));
  for (const [fromKey, actor] of spots) {
    const from = fromKey.split('|')[0]!;
    for (const type of AUTOMATED_EVENTS) {
      const next = createActor(directionMachine, { snapshot: actor.getPersistedSnapshot() }).start();
      const event = probe(type);
      if (next.getSnapshot().can(event)) next.send(event);
      const to = stateKey(next.getSnapshot().value);
      if (to === 'approved' && from !== 'approved') assert.fail(`${from} reached approved on automated ${type}`);
      if (to === 'moved' && from !== 'moved') assert.fail(`${from} reached moved on automated ${type}`);
    }
    const approve = createActor(directionMachine, { snapshot: actor.getPersistedSnapshot() }).start();
    if (from !== 'awaitingApproval' && from !== 'approved') {
      approve.send(probe('HE_APPROVES'));
      assert.notEqual(stateKey(approve.getSnapshot().value), 'approved', `${from} accepted HE_APPROVES`);
    }
    const move = createActor(directionMachine, { snapshot: actor.getPersistedSnapshot() }).start();
    if (from !== 'approved' && from !== 'moved') {
      move.send(probe('HE_MOVED'));
      assert.notEqual(stateKey(move.getSnapshot().value), 'moved', `${from} accepted HE_MOVED`);
    }
  }
});

test('edits clear approval and a move without a person or destination record is refused', () => {
  const edited = toApproved();
  const version = edited.getSnapshot().context.version;
  edited.send(probe('HE_CHANGES'));
  assert.equal(edited.getSnapshot().value, 'packPreview');
  assert.equal(edited.getSnapshot().context.approvedVersion, null);
  assert.equal(edited.getSnapshot().context.version, version + 1);
  edited.send(probe('HE_REVIEWS'));
  edited.send(probe('HE_MOVED'));
  assert.equal(edited.getSnapshot().value, 'awaitingApproval');
  const stale = toApproved();
  stale.send({ type: 'HE_MOVED', record: 'robot' } as DirectionEvent);
  assert.equal(stale.getSnapshot().value, 'approved');
  const preview = start();
  sendAll(preview, [
    probe('DESCRIBE'), probe('POINTED'), probe('PICK'), probe('SCREEN_PASS'),
    probe('PREPARE'), probe('RESEARCHED'), probe('DRAFTED'),
  ]);
  preview.send(probe('HE_EDITS'));
  assert.equal(preview.getSnapshot().value, 'packDraft');
  assert.equal(preview.getSnapshot().context.approvedVersion, null);
});

test('empty or stale market reaches alternatives', () => {
  const actor = start();
  actor.send(probe('DESCRIBE'));
  actor.send({ type: 'POINTED', destinations: 0, marketUsable: true, moves: [moveOf('skill')] });
  assert.equal(actor.getSnapshot().value, 'alternatives');
  const stale = start();
  stale.send(probe('DESCRIBE'));
  stale.send({ type: 'POINTED', destinations: 3, marketUsable: false, moves: [moveOf('study')] });
  assert.equal(stale.getSnapshot().value, 'alternatives');
});

test('EDIT back to ask clears the previous pick, unchecked and record', () => {
  const actor = start();
  sendAll(actor, [
    probe('DESCRIBE'), probe('POINTED'), probe('PICK'), probe('SCREEN_PASS'),
    probe('PREPARE'), probe('RESEARCHED'), probe('DRAFTED'), probe('HE_REVIEWS'),
    probe('HE_SKIPS'), probe('BACK'), probe('EDIT'),
  ]);
  assert.equal(actor.getSnapshot().value, 'ask');
  assert.equal(actor.getSnapshot().context.id, null);
  assert.equal(actor.getSnapshot().context.kind, null);
  assert.deepEqual(actor.getSnapshot().context.unchecked, []);
  assert.equal(actor.getSnapshot().context.record, null);
  actor.send(probe('DESCRIBE'));
  actor.send(probe('POINTED'));
  assert.equal(actor.getSnapshot().context.id, null);
  assert.equal(actor.getSnapshot().context.kind, null);
  assert.deepEqual(actor.getSnapshot().context.unchecked, [UNCHECKED_POINTING, UNCHECKED_SALARY]);
});

test('PICK refuses an unknown id and clears leftover unchecked and record', () => {
  const actor = start();
  sendAll(actor, [probe('DESCRIBE'), probe('POINTED')]);
  actor.send({ type: 'PICK', id: 'ghost', kind: 'person' });
  assert.equal(actor.getSnapshot().value, 'results');
  assert.equal(actor.getSnapshot().context.id, null);
  const leftover = createActor(directionMachine, {
    snapshot: {
      ...actor.getPersistedSnapshot(),
      context: {
        ...actor.getSnapshot().context,
        unchecked: ['company facts'],
        record: 'personWord',
      },
    },
  }).start();
  leftover.send(probe('PICK'));
  assert.equal(leftover.getSnapshot().value, 'screening');
  assert.deepEqual(leftover.getSnapshot().context.unchecked, [UNCHECKED_SCREENING]);
  assert.equal(leftover.getSnapshot().context.record, null);
});

test('an edit after approval blocks recording a move', () => {
  const actor = toApproved();
  const version = actor.getSnapshot().context.version;
  assert.equal(actor.getSnapshot().context.approvedVersion, version);
  actor.send(probe('HE_CHANGES'));
  assert.equal(actor.getSnapshot().value, 'packPreview');
  actor.send({ type: 'HE_MOVED', record: 'personWord' });
  assert.notEqual(actor.getSnapshot().value, 'moved');
  const stale = createActor(directionMachine, {
    snapshot: {
      ...actor.getPersistedSnapshot(),
      value: 'approved',
      context: {
        ...actor.getSnapshot().context,
        version: version + 1,
        approvedVersion: version,
      },
    },
  }).start();
  assert.equal(stale.getSnapshot().value, 'approved');
  stale.send({ type: 'HE_MOVED', record: 'personWord' });
  assert.equal(stale.getSnapshot().value, 'approved');
  stale.send(probe('HE_CHANGES'));
  stale.send(probe('HE_REVIEWS'));
  stale.send(probe('HE_APPROVES'));
  stale.send({ type: 'HE_MOVED', record: 'personWord' });
  assert.equal(stale.getSnapshot().value, 'moved');
});
